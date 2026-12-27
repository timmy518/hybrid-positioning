"use strict";

const { test } = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");
const { parse, layout, seconds, maxEvents } = require("./model.js");

const script = name => fs.readFileSync(path.join(__dirname, name), "utf8");
const sample = vm.runInNewContext(script("demo.js") + "\ndemoJSONL");
const row = JSON.parse(sample.split("\n")[0]);
const input = (...events) => events.map(event => JSON.stringify(event)).join("\r\n");
const after = (changed = {}) => ({ ...row, line: 2, received_ms: 2000, ...changed });

test("synthetic sample exercises both axes, retained readings, holds and withdrawal", () => {
  const rows = parse("\uFEFF" + sample + "\n");
  assert.ok(rows.length > 10);
  assert.equal(rows[0].xy.east, 0);
  assert.equal(rows[0].z.up, 0);
  assert.equal(rows[1].sync, false);
  assert.equal(rows[2].sync, true);
  assert.equal(layout(rows, "up").points[1].repeated, true);
  assert.equal(layout(rows, "msl").points[2].repeated, false);
  assert.ok(rows.some(r => r.zState === "held" && !r.z && r.xy));
  assert.ok(rows.some(r => r.state === "held" && !r.xy && r.z));
  assert.ok(rows.some(r => r.zReason === "stale" && !r.z));
  assert.equal(rows.at(-1).reason, "revoked");
});

test("a rejected event need not erase fresh data or refresh its timestamp", () => {
  const rows = parse(input(row, after({ reason: "stale", measured_ms: 0, synchronized: false })));
  assert.equal(rows[1].measured, 0n);
  assert.equal(rows[1].xy.measured, 1000n);
  assert.equal(rows[1].z.measured, 1000n);
  assert.equal(rows[1].sync, false);
  assert.equal(layout(rows, "msl").points[1].repeated, true);
});

test("co-timed axes can have distinct origins", () => {
  const [r] = parse(input(after({ vertical: { ...row.vertical, reference_ms: 500 } })));
  assert.equal(r.sync, true);
  assert.equal(r.sameOrigin, false);
});

test("each axis breaks independently on origin changes or withheld results", () => {
  const points = layout(parse(input(row,
    after({ local: { ...row.local, reference_ms: 2000, measured_ms: 2000 } }),
    after({ state: "held", vertical: { ...row.vertical, reference_ms: 2000, measured_ms: 2000 } }),
    after({ vertical: { ...row.vertical, state: "held" } }),
    after({ reason: "revoked", state: "disabled" }),
    after()
  )), "msl").points;
  assert.notEqual(points[0].frame, points[1].frame);
  assert.equal(points[1].join, true);
  assert.equal(points[2].frame, null);
  assert.equal(points[2].join, false);
  assert.ok(points[3].frame);
  assert.equal(points[3].value, null);
  assert.equal(points[4].value, null);
  assert.equal(points[4].frame, null);
  assert.equal(points[5].join, false);
  assert.notEqual(points[5].frame, points[3].frame);
});

test("relative-only height survives absent XY, missing error stays unknown, no fallback to position", () => {
  const rows = parse(input(after({
    state: "candidate", area_id: 0, local: null, position: { msl_m: 123 },
    vertical: { ...row.vertical, state: "relative", up_m: -3, msl_m: null, error_m: null }
  })));
  assert.equal(rows[0].area, 0);
  assert.equal(rows[0].xy, null);
  assert.equal(rows[0].sync, null);
  assert.equal(rows[0].z.error, null);
  assert.equal(layout(rows, "msl").points[0].value, null);
  assert.equal(layout(rows, "up").points[0].value, -3);
  assert.ok(!("position" in rows[0]));
});

test("delivery order is stable for ties and backward times, including a single row", () => {
  const ties = parse(input(row, after({ received_ms: 1000 }), after()));
  assert.deepEqual(layout(ties, "msl").points.map(p => p.x), [0, 0, 1]);
  const reverse = layout(ties.reverse(), "up");
  assert.equal(reverse.byTime, false);
  assert.deepEqual(reverse.points.map(p => p.x), [0, 0.5, 1]);
  assert.equal(reverse.points[1].join, false);
  assert.equal(reverse.frames.length, 2);
  assert.equal(layout([ties[0]], "msl").points[0].x, 0.5);
  assert.equal(seconds(-12n), "-0.012");
});

test("u64 adjacent origins stay distinct or fail safely without JSON token support", () => {
  const text = input(row, after()).split("\r\n").map((s, i) =>
    s.replaceAll(":1000", ":1844674407370955161" + (4 + i)).replace(":2000", ":18446744073709551615")
  ).join("\n");
  if (!JSON.parse("1", (k, v, ctx) => ctx?.source)) {
    assert.throws(() => parse(text), /format/);
    return;
  }
  const rows = parse(text);
  assert.equal(rows[1].received - rows[0].received, 1n);
  assert.equal(layout(rows, "up").frames.length, 2);
  assert.equal(layout(rows, "msl").points[1].join, false);
  assert.throws(() => parse(text.replace("51615", "51616")), /format/);
});

test("invalid files produce bounded diagnostics with no raw input or partial results", () => {
  assert.throws(() => parse("\r\n "), /empty/);
  for (const invalid of [{ type: "motion" }, { schema: 1 }, { baseline: {}, candidate: {} },
    { ...row, reason: "<script>" }, { ...row, received_ms: -1 }, { ...row, mode: "system" },
    { ...row, local: { ...row.local, error_m: -1 } }, { ...row, synchronized: "true" }]) {
    assert.throws(() => parse(input(row, invalid)), /format/);
  }
  assert.throws(() => parse(input(row) + "\n\ninvalid-data"), e => e.line === 3 && e.message === "format");
  assert.throws(() => parse((input(row) + "\n").repeat(maxEvents + 1)), /limit/);
});

test("canvas plots handle zero range, single points, ties, withheld and missing channels", () => {
  const charts = vm.runInNewContext(script("charts.js") + "\nCharts", { window: { devicePixelRatio: 2 } });
  const ctx = new Proxy({}, { get: () => (...args) => {
    for (const arg of args) if (typeof arg === "number") assert.ok(Number.isFinite(arg));
  } });
  const canvas = { getContext: () => ctx, getBoundingClientRect: () => ({ width: 320, height: 230 }) };
  for (const rows of [parse(sample), parse(input(row)), parse(input(row, row))]) {
    for (const key of ["msl", "up"]) {
      const view = layout(rows, key);
      rows.forEach((r, index) => {
        const hit = charts.path(canvas, rows, view, index);
        assert.equal(!!hit, !!r.xy);
        if (rows.length === 1) assert.equal(hit(176, 106), 0);
        const seek = charts.height(canvas, rows, view, index);
        assert.equal(seek(0), 0);
      });
    }
  }
  const rows = parse(input(after({ vertical: { ...row.vertical, msl_m: null } })));
  assert.equal(charts.height(canvas, rows, layout(rows, "msl"), 0), null);
});
