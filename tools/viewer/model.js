// Shared by the offline page and the Node tests. Keep only fields used by the viewer.
"use strict";

const Replay = (() => {
  const maxBytes = 16 * 1024 * 1024;
  const maxEvents = 20000;
  const states = ["confirmed", "estimated", "relative", "unknown", "candidate", "held", "disabled"];
  const modes = ["independent", "device_gnss", "system"];
  const valid = state => ["confirmed", "estimated", "relative"].includes(state);
  const tag = value => typeof value === "string" && /^[a-z][a-z0-9_]{0,47}$/.test(value);
  const number = value => Number.isFinite(value) && Math.abs(value) <= 1e12;
  const error = value => number(value) && value >= 0;
  const time = value => typeof value === "bigint" && value >= 0n && value <= 18446744073709551615n;
  const optional = (value, test) => value === null || test(value);

  function check(condition) {
    if (!condition) throw new Error("format");
  }

  // Modern JS exposes the original token even when Number would round a u64.
  function timestamp(key, value, context) {
    if (!key.endsWith("_ms") || value === null) return value;
    check(typeof value === "number" && Number.isInteger(value));
    if (context?.source) {
      check(/^\d{1,20}$/.test(context.source));
      return BigInt(context.source);
    }
    check(Number.isSafeInteger(value));
    return BigInt(value);
  }

  function decision(row) {
    check(row?.schema === 2 && modes.includes(row.mode) && states.includes(row.state));
    check(Number.isSafeInteger(row.line) && row.line > 0 && time(row.measured_ms) && time(row.received_ms));
    check(tag(row.reason) && optional(row.source, tag) && typeof row.synchronized === "boolean");
    check(optional(row.area_id, n => Number.isInteger(n) && n >= 0 && n <= 4294967295));
    const l = row.local;
    const v = row.vertical;
    check(l === null || (number(l.east_m) && number(l.north_m) && error(l.error_m)
      && time(l.measured_ms) && time(l.reference_ms)));
    check(states.includes(v?.state) && tag(v.reason) && optional(v.source, tag));
    check(optional(v.measured_ms, time) && optional(v.reference_ms, time)
      && optional(v.msl_m, number) && optional(v.up_m, number) && optional(v.error_m, error));

    const disabled = row.state === "disabled" || row.reason === "revoked";
    const xy = !disabled && valid(row.state) && l !== null ? {
      east: l.east_m, north: l.north_m, error: l.error_m, source: row.source,
      measured: l.measured_ms, reference: l.reference_ms
    } : null;
    const z = !disabled && valid(v.state) && v.measured_ms !== null
      && (v.msl_m !== null || v.up_m !== null) ? {
        msl: v.msl_m, up: v.up_m, error: v.error_m, source: v.source,
        measured: v.measured_ms, reference: v.reference_ms
      } : null;
    let xyz = null;
    if (!disabled && row.xyz != null) {
      const point = row.xyz;
      check(xy && z && row.synchronized && xy.reference === z.reference &&
        point.reference_ms === xy.reference && point.horizontal_ms === xy.measured &&
        point.vertical_ms === z.measured && point.x_m === xy.east &&
        point.y_m === xy.north && point.z_m === z.up && z.up !== null);
      xyz = [point.x_m, point.y_m, point.z_m];
    }
    return {
      xyz,
      line: row.line, received: row.received_ms, measured: row.measured_ms, mode: row.mode,
      state: row.state, reason: row.reason, zState: disabled ? "disabled" : v.state,
      zReason: v.reason, xy, z, area: disabled ? null : row.area_id,
      sync: xy && z ? row.synchronized : null,
      sameOrigin: !!(xy && z && xy.reference === z.reference)
    };
  }

  function parse(text) { return parseRows(text.split("\n")); }

  function parseRows(lines) {
    const rows = [];
    let line = 0;
    for (const raw of lines) {
      line++;
      if (!raw.trim()) continue;
      if (rows.length >= maxEvents) throw new Error("limit");
      try {
        const row = decision(JSON.parse(raw.trim(), timestamp));
        check(!rows.length || row.mode === rows[0].mode);
        rows.push(row);
      } catch {
        // Never include file content, a filename or the original parser exception.
        throw Object.assign(new Error("format"), { line });
      }
    }
    if (!rows.length) throw new Error("empty");
    return rows;
  }

  function connected(a, b, axis) {
    if (!a || !b || b.received < a.received) return false;
    const p = a[axis], q = b[axis];
    if (!p || !q || p.reference === null || p.reference !== q.reference || p.measured > q.measured) {
      return false;
    }
    if (axis === "xy" && (a.state === "relative") !== (b.state === "relative")) return false;
    return true;
  }

  // Preserve delivery order, including simultaneous and rejected out-of-order events.
  function layout(rows, key) {
    const last = rows.length - 1;
    const byTime = rows[last].received > rows[0].received
      && rows.every((r, i) => !i || rows[i - 1].received <= r.received);
    const duration = rows[last].received - rows[0].received;
    const frames = [];
    let frame;
    const points = rows.map((r, i) => {
      const prev = rows[i - 1];
      if (r.xy) {
        if (!connected(prev, r, "xy")) {
          frame = { start: i, end: i };
          frames.push(frame);
        }
        frame.end = i;
      }
      const value = r.z?.[key] ?? null;
      return {
        x: byTime ? Number(r.received - rows[0].received) / Number(duration)
          : last === 0 ? 0.5 : i / last,
        frame: r.xy ? frame : null,
        value,
        join: value !== null && connected(prev, r, "z") && prev.z[key] !== null,
        repeated: value !== null && connected(prev, r, "z")
          && r.z.measured === prev.z.measured && value === prev.z[key]
      };
    });
    return { points, byTime, duration, frames };
  }

  function seconds(ms) {
    const sign = ms < 0n ? "-" : "";
    const n = ms < 0n ? -ms : ms;
    return sign + String(n / 1000n) + "." + String(n % 1000n).padStart(3, "0");
  }

  return { parse, parseRows, layout, seconds, maxBytes, maxEvents };
})();

if (typeof module !== "undefined") module.exports = Replay;
