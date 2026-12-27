"use strict";
// Run after compiling the wasm32 hp_web example. No npm packages required.
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const HPWeb = require("../tools/viewer/engine.js");
const Replay = require("../tools/viewer/model.js");
const wasm = fs.readFileSync(process.argv[2] || "target/wasm32-unknown-unknown/release/examples/hp_web.wasm");
const examples = path.join(__dirname, "../examples");

function same(a, b, key) {
  if (typeof a === "number" && !Number.isInteger(a)) {
    assert.equal(typeof b, "number");
    assert.ok(Math.abs(a - b) <= Math.max(1e-9, 1e-12 * Math.abs(a)), key);
  } else if (a !== null && typeof a === "object") {
    assert.deepEqual(Object.keys(a).sort(), Object.keys(b).sort(), key);
    for (const field of Object.keys(a)) same(a[field], b[field], key + "." + field);
  } else {
    assert.equal(a, b, key);
  }
}

assert.deepEqual(WebAssembly.Module.imports(new WebAssembly.Module(wasm)), []);
let total = 0;
for (const name of fs.readdirSync(path.join(examples, "replay")).filter(f => f.endsWith(".jsonl"))) {
  const input = fs.readFileSync(path.join(examples, "replay", name), "utf8");
  const reference = fs.readFileSync(path.join(examples, "expected", name), "utf8").trim().split(/\r?\n/);
  const output = [...HPWeb.decisions(wasm, input, 0, name === "controls.jsonl" ? 4 : 0)];
  assert.equal(output.length, reference.length);
  assert.equal(Replay.parseRows(output).length, reference.length);
  output.forEach((row, i) => same(JSON.parse(reference[i]), JSON.parse(row), name + " #" + (i + 1)));
  total += output.length;
}
assert.ok(total >= 66);
const tick = '{"type":"tick","measured_ms":18446744073709551615,"received_ms":18446744073709551615}';
assert.match([...HPWeb.decisions(wasm, tick)][0], /"received_ms":18446744073709551615/);
for (const invalid of ["", "secret", " ".repeat(65537), tick + "\n\n" + tick]) {
  assert.throws(() => [...HPWeb.decisions(wasm, invalid)], { message: "input" });
}
assert.throws(() => [...HPWeb.decisions(wasm, tick, 3)], { message: "policy" });
assert.throws(() => [...HPWeb.decisions(wasm, tick, 0, -1)], { message: "policy" });
const fix = '{"type":"fix","source":"system","measured_ms":1,"received_ms":2,"latitude_deg":1,"longitude_deg":1,"horizontal_error_m":2}';
assert.equal(JSON.parse([...HPWeb.decisions(wasm, fix)][0]).reason, "source_excluded");
assert.equal(JSON.parse([...HPWeb.decisions(wasm, fix, 2)][0]).state, "confirmed");
assert.equal(JSON.parse([...HPWeb.decisions(wasm, tick, 2)][0]).position, null);
console.log("WebAssembly matched " + total + " decisions, including coordinates, heights and rejection reasons");
