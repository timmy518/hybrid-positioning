"""Synthetic, deterministic fixtures. No hardware or Rust build required."""

import contextlib
import io
import json
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

import hp_eval as hp


def event(t, source="satellite", **extra):
    return dict(type="fix", measured_ms=t, received_ms=t, source=source,
                latitude_deg=0, longitude_deg=0, horizontal_error_m=2, **extra)


def decision(i, t, fix=True, schema=2):
    row = dict(line=i, schema=schema, measured_ms=t, received_ms=t, core_version="0.1.0",
               state="confirmed" if fix else "unknown", reason="fix" if fix else "tick",
               position=None, relative=None, relative_height=None)
    if fix:
        row["position"] = dict(latitude_deg=0, longitude_deg=0, horizontal_error_m=2,
                               msl_m=10, measured_ms=t, fix_ms=t)
    if schema == 2:
        row.update(core_version="0.2.0", source="satellite" if fix else None,
                   mode="independent", local=None, synchronized=fix, area_id=None,
                   vertical=dict(msl_m=10 if fix else None, error_m=1 if fix else None))
    return row


def reference(i, t, **values):
    return dict(line=i, measured_ms=t, received_ms=t, source="independent", **values)


def run(*args):
    out, err = io.StringIO(), io.StringIO()
    with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
        status = hp.main(list(map(str, args)))
    return status, out.getvalue(), err.getvalue()


class Evaluation(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.folder = Path(temp.name)

    def write(self, name, *items):
        path = self.folder / name
        text = "".join((item if isinstance(item, str) else json.dumps(item)) + "\n"
                       for item in items)
        path.write_text(text, encoding="utf-8")
        return path

    def report(self, *args):
        status, result, err = run(*args)
        self.assertEqual((status, err), (0, ""))
        return json.loads(result)

    def test_csv_exact_units_and_sources(self):
        path = self.write("events", "type,source,measured_us,received_us,pressure_hpa,"
                          "latitude_deg,longitude_deg,horizontal_error_m,msl_m,vertical_error_m",
                          "pressure,barometer,1999,2001,999.5,,,,,",
                          "fix,radio,1500,3000,,0,0,3,0,2",
                          "revoke,,4000,4000,,,,,,")
        code, result, err = run("csv", path)
        self.assertEqual((code, err), (0, ""))
        pressure, fix, revoke = hp.rows(result.splitlines(), hp.event)
        self.assertEqual(pressure, dict(schema=2, type="pressure", source="barometer",
                                        measured_ms=1, received_ms=2, pressure_pa=99950))
        self.assertEqual((fix["measured_ms"], fix["received_ms"], fix["source"]), (1, 3, "radio"))
        self.assertEqual(fix["msl_m"], 0)
        self.assertNotIn("source", revoke)

    def test_csv_malformed_and_private(self):
        header = "type,source,measured_ms,received_ms,pressure_pa"
        for value in ("pressure,private-token,0,2,100000", "pressure,barometer,0,,100000",
                      "pressure,,1,2,100000", "pressure,barometer,2,1,100000",
                      "pressure,barometer,1,1,nan", "pressure,barometer,1,1,private-token",
                      "pressure,barometer,1,1,1,2", "tick,,0,18446744073709551616,"):
            status, out, err = run("csv", self.write("bad", header, value))
            self.assertEqual((status, out), (1, ""))
            self.assertNotIn("private-token", err)
        with self.assertRaises(hp.Invalid):
            list(hp.from_csv([header + ",source"]))

    def test_fix_export_needs_real_receipts(self):
        header = ("# Fix,Provider,LatitudeDegrees,LongitudeDegrees,AltitudeMeters,SpeedMps,"
                  "AccuracyMeters,BearingDegrees,UnixTimeMillis,SpeedAccuracyMps,"
                  "BearingAccuracyDegrees,elapsedRealtimeNanos,VerticalAccuracyMeters,MockLocation")
        fix = "Fix,GPS,0,0,9876,0,3,0,1234,,,9007199254999999,10,0"
        path = self.write("logger", "# private-token", header, "Raw,private-token",
                          fix, fix.replace("GPS", "FUSED"))
        status, csv, err = run("gnsslogger", path)
        self.assertEqual(status, 0)
        self.assertIn("received_ns", err)
        self.assertNotIn("private-token", csv + err)
        self.assertNotIn("9876", csv)
        self.assertNotIn("1234", csv)
        self.assertEqual(run("csv", self.write("missing", csv.strip()))[0], 1)
        filled = csv.replace("999999,,", "999999,9007199255000000,")
        first, second = list(hp.from_csv(filled.splitlines()))
        self.assertEqual((first["measured_ms"], first["received_ms"]), (9007199254, 9007199255))
        self.assertEqual((first["source"], second["source"]), ("device_gnss", "system"))
        self.assertNotIn("msl_m", first)
        for invalid in ((fix,), (header, fix[:-1] + "1"), (header,)):
            self.assertEqual(run("gnsslogger", self.write("bad", *invalid))[0], 1)

    def test_diff_versions_and_field_groups(self):
        old = self.write("v1", decision(1, 0, schema=1))
        new = self.write("v2", decision(1, 0))
        self.assertEqual(self.report("diff", old, new)["changed_rows"], 0)
        row = decision(1, 0)
        row.update(reason="tick", synchronized=False)
        row["position"]["latitude_deg"] = 12.3456789
        changed = self.write("changed", row)
        result = self.report("diff", old, changed)
        self.assertEqual(result["changed_by_field"], dict(position=1, reason=1))
        self.assertNotIn("12.3456789", str(result))
        self.assertEqual(self.report("diff", new, changed)["changed_by_field"]["synchronized"], 1)

    def test_metrics_independent_axes_and_bounds(self):
        a, b, c = decision(1, 1), decision(2, 2, False), decision(3, 3)
        b["vertical"].update(msl_m=10, error_m=None)
        result = self.report("metrics", self.write("results", a, b, c),
                             self.write("truth", reference(1, 1, latitude_deg=0,
                                                           longitude_deg=0, msl_m=11),
                                        reference(2, 2, latitude_deg=0, longitude_deg=0, msl_m=13),
                                        reference(3, 3, latitude_deg=0, longitude_deg=0.001)),
                             "--horizontal-m", 10, "--vertical-m", 1)
        xy, z = result["horizontal"], result["vertical"]
        self.assertEqual(xy["coverage"], 2 / 3)
        self.assertEqual(xy["false_output_fraction"], 0.5)
        self.assertEqual(xy["empirical_coverage"], 0.5)
        self.assertAlmostEqual(xy["p50_m"], 55.59754, places=4)
        self.assertAlmostEqual(xy["p95_m"], 105.63533, places=4)
        self.assertEqual((z["p50_m"], z["p95_m"], z["coverage"]), (2, 2.9, 1))
        self.assertEqual((z["bounded_outputs"], z["empirical_coverage"]), (1, 1))
        self.assertEqual(z["false_output_fraction"], 0.5)

    def test_missing_and_legacy(self):
        ref = reference(1, 1, latitude_deg=0, longitude_deg=0)
        empty = hp.metrics([decision(1, 1, False)], [ref], 1, 1)
        self.assertEqual(empty["horizontal"]["coverage"], 0)
        self.assertIsNone(empty["horizontal"]["false_output_fraction"])
        self.assertIsNone(empty["vertical"]["coverage"])
        self.assertIsNone(empty["horizontal"]["p95_m"])
        z = hp.metrics([decision(1, 1, schema=1)], [reference(1, 1, msl_m=8)], 1, 1)["vertical"]
        self.assertEqual(z["p95_m"], 2)
        self.assertIsNone(z["empirical_coverage"])

    def test_reject_misaligned_or_invalid_inputs(self):
        results = self.write("results", decision(1, 0))
        for invalid in ([], [reference(2, 0)], [reference(1, 1)],
                        [dict(reference(1, 0), source="system")], [reference(1, 0, latitude_deg=1)],
                        ['{"private-token":1,"private-token":2}'], ["{private-token"], [""],
                        [dict(reference(1, 0), received_ms=False)]):
            status, out, err = run("metrics", results, self.write("bad", *invalid),
                                   "--horizontal-m", 1, "--vertical-m", 1)
            self.assertEqual((status, out), (1, ""))
            self.assertNotIn("private-token", err)
        self.assertEqual(run("diff", results, self.write("bad", decision(1, 1)))[0], 1)

    def test_masks_are_selective_and_preserve_event_clock(self):
        other = [event(100, s) for s in ("device_gnss", "verified", "radio", "system")]
        implicit = event(100)
        del implicit["source"]
        other += [implicit, dict(type="revoke", measured_ms=100, received_ms=100)]
        events = [event(99), dict(event(80), received_ms=100), *other,
                  dict(type="altitude", source="satellite", msl_m=1,
                       measured_ms=101, received_ms=101), event(10100)]
        status, data, err = run("mask", self.write("data", *events),
                                "--start-ms", 100, "--seconds", 10)
        self.assertEqual((status, err), (0, ""))
        masked = hp.rows(data.splitlines(), hp.event)
        self.assertEqual(masked[1], dict(type="tick", measured_ms=80, received_ms=100))
        self.assertEqual(masked[2:-2], other)
        self.assertEqual(masked[-2]["type"], "tick")
        self.assertEqual((masked[0], masked[-1]), (events[0], events[-1]))

    def test_six_runs_recovery_and_short_windows(self):
        def synthetic_replay(command, input, **kwargs):
            self.assertEqual(command[1:], ["--mode", "independent", "-"])
            lines = []
            for i, row in enumerate(hp.rows(input.decode().splitlines(), hp.event), 1):
                d = decision(i, row["received_ms"], row["type"] == "fix")
                d["measured_ms"] = row["measured_ms"]
                d["source"] = row.get("source")
                lines.append(hp.encode(d))
            return subprocess.CompletedProcess(command, 0, "\n".join(lines).encode())

        path = self.write("input", event(0), event(100), event(500, "radio"),
                          dict(event(9999), received_ms=10100), event(10130, "radio"), event(10200))
        with patch("hp_eval.subprocess.run", side_effect=synthetic_replay) as runner:
            trials = self.report("outages", path, "--start-ms", 100, "--replay", "test")["trials"]
        self.assertEqual(runner.call_count, 6)
        self.assertEqual([r["duration_s"] for r in trials], [10, 30, 60, 300, 600, 1800])
        self.assertEqual(trials[0]["return_ms"], 100)
        self.assertEqual(trials[0]["coverage"], 0.5)
        self.assertEqual(trials[0]["first_missing_ms"], 0)
        self.assertTrue(trials[0]["spans_window"])
        self.assertFalse(trials[1]["spans_window"])
        self.assertIsNone(trials[1]["return_ms"])

    def test_receiver_trials_and_unobserved_return(self):
        def replay(inputs, mode):
            self.assertEqual(mode, "device_gnss")
            return [dict(decision(i, row["received_ms"], row["type"] == "fix"),
                         mode=mode, source=row.get("source"))
                    for i, row in enumerate(inputs, 1)]

        samples = [event(0, "device_gnss"), event(1000, "device_gnss")]
        samples.extend(event(1000 + s * 1000, "device_gnss") for s in hp.DURATIONS)
        for i, seconds in enumerate(hp.DURATIONS, 1):
            trial = hp.outage(samples, 1000, seconds, "device_gnss", replay)
            self.assertEqual((trial["dropped"], trial["return_ms"]), (i, 0))
            self.assertEqual(trial["coverage"], 0)
        empty = hp.outage(samples, 2000000, 10, "device_gnss", replay)
        self.assertIsNone(empty["coverage"])
        self.assertIsNone(empty["return_ms"])
        with self.assertRaises(hp.Invalid):
            list(hp.masked(samples, 0, 2000, "radio"))

    def test_bad_event_and_replay_errors_are_private(self):
        private = self.write("unknown", event(1, note="private-token"))
        failure = subprocess.CompletedProcess([], 1, b"", b"private-token")
        with patch("hp_eval.subprocess.run", return_value=failure) as runner:
            for path in (private, self.write("session", event(1))):
                status, out, err = run("outages", path, "--start-ms", 0, "--replay", "test")
                self.assertEqual((status, out), (1, ""))
                self.assertNotIn("private-token", err)
            self.assertEqual(runner.call_count, 1)


if __name__ == "__main__":
    unittest.main()
