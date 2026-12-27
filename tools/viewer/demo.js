"use strict";

// Synthetic schema 2 snapshots, restricted to fields displayed by the viewer.
// Each tuple is a local endpoint (east, north) and its rise from the ramp entrance.
// Motion arrives first, then the matching climb. No live sensor data is used.
const demoJSONL = (() => {
  const ramp = [
    [0, 0, 0], [5, 0, 0.1], [10, 1, 0.4], [14, 4, 0.9], [16, 8, 1.4],
    [16, 12, 1.9], [18, 16, 2.3], [22, 18, 2.5], [28, 18, 2.5],
    [33, 16, 2.6], [35, 12, 2.9], [35, 8, 3.5], [37, 4, 4.1],
    [41, 2, 4.6], [47, 2, 5], [52, 4, 5.1], [55, 8, 5.1],
    [55, 13, 5.2], [55, 18, 5.2]
  ];
  const events = [];
  const height = (state, reason, msl_m = null, up_m = null, error_m = null,
    measured_ms = null, reference_ms = null, source = null) =>
    ({ state, reason, msl_m, up_m, error_m, measured_ms, reference_ms, source });
  let local = null;
  let vertical = height("confirmed", "altitude", 50, 0, 0.6, 1000, 1000, "verified");

  function add(time, state, reason, delay = 0) {
    events.push(JSON.stringify({
      schema: 2, line: events.length + 1, mode: "independent", measured_ms: time, received_ms: time + delay,
      state, reason, local, vertical, area_id: null,
      source: !local ? null : state === "confirmed" ? "verified" : "inertial",
      synchronized: local !== null && vertical.measured_ms !== null
        && Math.abs(local.measured_ms - vertical.measured_ms) <= 250
    }));
  }

  ramp.forEach(([east_m, north_m, rise], i) => {
    const time = 1000 + i * 1000;
    local = { east_m, north_m, measured_ms: time, reference_ms: 1000, error_m: i * 0.2 };
    if (!i) return add(time, "confirmed", "fix");
    add(time, "estimated", "motion");
    vertical = height("estimated", "climb", 50 + rise, rise, 0.6 + i * 0.05, time, 1000, "inertial");
    add(time, "estimated", "climb", 400);
  });
  vertical = height("held", "vertical_conflict");
  add(20000, "estimated", "vertical_conflict");
  vertical = height("confirmed", "altitude", 55, 0, 0.7, 21000, 21000, "verified");
  add(21000, "estimated", "altitude");
  local = null;
  add(22000, "held", "conflict");
  vertical = height("unknown", "stale");
  add(27000, "held", "conflict");
  vertical = height("disabled", "revoked");
  add(28000, "disabled", "revoked");
  return events.join("\n");
})();
