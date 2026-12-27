"""Synthetic timing tests independent of the host's wall clock."""
import contextlib
import io
from pathlib import Path
import random
import tempfile
import unittest
from unittest.mock import patch

import hp_eval as hp
import timing


def row(t, r, kind="pressure"):
    event = dict(type=kind, measured_ms=t, received_ms=r)
    if kind == "pressure":
        event["pressure_pa"] = 100000
    return event


def log(events, **updates):
    header = dict(version=1, device_slot=1, boot=1, clock="elapsed_realtime",
                  uncertainty_ns="10", utc_offset_ns=None, calibration=1, map=None)
    header.update(updates)
    return [hp.encode(header)] + [
        hp.encode(dict(line=i, measured_ns=str(e["measured_ms"] * 1000000),
                       received_ns=str(e["received_ms"] * 1000000)))
        for i, e in enumerate(events, 1)
    ]


def timeline(events):
    return timing.timeline(events, timing.clock_log(log(events), events))


class Timing(unittest.TestCase):
    def test_order_and_ties(self):
        events = [row(9, 9), row(2, 12), row(2, 12), row(13, 13)]
        indices, ideal, delays, kept = timeline(events)
        self.assertEqual(indices, [1, 2, 0, 3])
        self.assertEqual(ideal, [row(2, 2), row(2, 2), row(9, 9), row(13, 13)])
        self.assertEqual(delays, [0, 10000000, 10000000, 0])
        self.assertEqual(events[1]["received_ms"], 12)
        self.assertEqual(kept, 0)

    def test_controls_do_not_revive_delayed_samples(self):
        events = [row(1, 1, "revoke"), row(0, 2), row(3, 3, "reset"), row(4, 5),
                  row(6, 6, "grant"), row(4, 8), row(6, 9), row(10, 12)]
        indices, ideal, delays, kept = timeline(events)
        self.assertEqual(indices, list(range(len(events))))
        self.assertEqual(ideal[:-1], events[:-1])
        self.assertEqual(delays, [2_000_000])
        self.assertEqual(kept, 4)

    def test_no_control_crossing_in_mixed_tapes(self):
        rng = random.Random(8823)
        events = []
        choices = sorted(timing.BARRIERS) + ["tick"] + ["pressure"] * 15
        for i in range(1200):
            kind = rng.choice(choices)
            t = rng.randint(0, i) if kind == "pressure" else i
            events.append(row(t, i, kind))
        indices, ideal, _, _ = timeline(events)
        self.assertEqual(sorted(indices), list(range(len(events))))
        times = [e["received_ms"] for e in ideal]
        self.assertEqual(times, sorted(times))
        for i, e in enumerate(events):
            if e["type"] in timing.BARRIERS:
                self.assertEqual(indices[i], i)
                self.assertEqual(ideal[i], e)

    def test_exact_ns_above_double_precision_and_submillisecond_sort(self):
        base = 10_000_000_000
        events = [row(base, base), row(base, base)]
        header = log(events, utc_offset_ns="-123")[0]
        lines = [header,
                 '{"line":1,"measured_ns":"10000000000000001","received_ns":"10000000000000002"}',
                 '{"line":2,"measured_ns":"10000000000000000","received_ns":"10000000000000003"}']
        clocks = timing.clock_log(lines, events)
        indices, _, delays, _ = timing.timeline(events, clocks)
        self.assertEqual(indices, [1, 0])
        self.assertEqual(delays, [1, 3])

    def test_invalid_clocks_rejected_before_launch(self):
        for events in ([], [row(3, 2)], [row(1, 3), row(2, 2)], [row(1, 3, "reset")]):
            with self.assertRaises(hp.Invalid):
                timing.compare(events, lambda *_: self.fail("launched replay"))

    def test_log_integrity_and_privacy(self):
        events = [row(2, 3)]
        valid = log(events)
        for invalid in (valid + valid[1:], log(events, boot=0), log(events, serial="secret"),
                        log(events, uncertainty_ns=1), log(events, utc_offset_ns="-9223372036854775809"),
                        log([row(2, 4)]), log(events, clock="utc"),
                        [valid[0], '{"line":1,"measured_ns":"2000000","received_ns":3000000}']):
            with self.assertRaises(hp.Invalid):
                timing.clock_log(invalid, events)
        with tempfile.TemporaryDirectory() as folder, patch("hp_eval.subprocess.run") as runner:
            source = Path(folder) / "private-recording"
            clocks = Path(folder) / "private-clocks"
            source.write_text(hp.encode(events[0]), encoding="utf-8")
            clocks.write_text(valid[0] + "\n" + '{"private":"hidden"}', encoding="utf-8")
            out, err = io.StringIO(), io.StringIO()
            with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
                code = timing.main([str(source), "--clock-log", str(clocks), "--replay", "unused"])
            self.assertEqual((code, out.getvalue()), (1, ""))
            self.assertNotIn("private", err.getvalue())
            self.assertNotIn("hidden", err.getvalue())
            runner.assert_not_called()


if __name__ == "__main__":
    unittest.main()
