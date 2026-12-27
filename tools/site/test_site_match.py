"""Synthetic cases only. Run with unittest discovery under tools/site."""

import codecs
import io
import json
import subprocess
import sys
import unittest
from contextlib import redirect_stderr
from pathlib import Path

from site_match import Site, U64, run

HERE = Path(__file__).resolve().parent
CATALOG = HERE / "synthetic.json"
PAIR = ["wifi_wwwwwwwwwwww", "ble_xxxxxxxxxxxx"]
OTHER = ["cell_ssssssssssss", "wifi_tttttttttttt"]
NEW = ["wifi_pppppppppppp", "ble_qqqqqqqqqqqq"]


def row(kind, m, r=None, **data):
    return dict(type=kind, measured_ms=m, received_ms=m if r is None else r, **data)


def scan(m, signals=PAIR, r=None):
    return row("scan", m, r, signals=signals)


def training(m, visit, kind="train", signals=NEW, **changes):
    record = row(kind, m, area_id=7, visit_id=visit, verified=True, signals=signals)
    return {**record, **changes}


def catalog():
    return json.loads(CATALOG.read_bytes())


class SiteTest(unittest.TestCase):
    def setUp(self):
        self.site = Site(catalog())

    def event(self, record):
        return self.site.push(record)[0]

    def report(self, record):
        event, diagnostic = self.site.push(record)
        self.assertEqual(event["type"], "tick")
        return diagnostic

    def test_evidence(self):
        self.assertEqual(self.event(scan(0, []))["type"], "tick")
        self.assertEqual(self.event(scan(1, PAIR[:1] + NEW[:1]))["type"], "tick")
        self.assertEqual(self.event(scan(2, OTHER)), {
            "type": "candidate", "source": "radio", "schema": 2, "area_id": 8,
            "measured_ms": 2, "received_ms": 2,
        })
        self.assertEqual(self.event(scan(3, PAIR + OTHER[:1]))["type"], "conflict")
        self.assertEqual(self.event(scan(4, PAIR + OTHER))["type"], "conflict")
        self.assertEqual(self.event(scan(5, [PAIR[0], "cell_yyyyyyyyyyyy"]))["type"], "candidate")
        self.assertEqual(self.event(scan(6, r=9)), {
            "type": "fix", "source": "radio", "schema": 2, "latitude_deg": 0.0,
            "longitude_deg": 0.0, "horizontal_error_m": 12, "measured_ms": 6,
            "received_ms": 9,
        })

    def test_fix_gates(self):
        for change in ("review", "error", "missing", "visits", "shared"):
            db = catalog()
            p = db["places"][0]
            if change == "review":
                p["anchor"]["reviewed"] = False
            elif change == "error":
                p["anchor"]["horizontal_error_m"] = 51
            elif change == "missing":
                del p["anchor"]
            elif change == "visits":
                p["visits"].pop()
            else:
                db["places"][1]["visits"][0]["signals"].append(PAIR[1])
            event, _ = Site(db).push(scan(1))
            self.assertEqual(event["type"], "conflict" if change == "shared" else "candidate")
            self.assertNotIn("latitude_deg", event)

    def test_times_and_boundaries(self):
        self.assertEqual(self.event(scan(10, r=5010))["type"], "fix")
        for m, r in ((10, 5010), (9, 5010), (11, 5012), (5500, 5012)):
            self.assertEqual(self.report(scan(m, r=r))["reason"], "time_rejected")
        self.assertEqual(self.event(row("reset", 5013))["type"], "reset")
        self.assertEqual(self.event(scan(5013))["type"], "tick")
        self.assertEqual(self.event(scan(5014))["type"], "fix")
        with self.assertRaises(ValueError):
            self.event(scan(5013))
        self.assertEqual(self.event(scan(U64))["received_ms"], U64)

    def test_network_never_locates(self):
        for t, (profile, vpn, roaming, reason) in enumerate([
            ([12, 35, 40], False, False, "comparison_only"),
            ([12, 35, 40], True, False, "vpn_or_roaming"),
            ([12, 35, 40], False, True, "vpn_or_roaming"),
            ([21, 27.5, 47.5], False, False, "ambiguous_route"),
            ([100, 100, 100], False, False, "no_route_match"),
        ]):
            d = self.report(row("network", t, rtt_ms=profile, vpn=vpn, roaming=roaming))
            self.assertEqual(d["reason"], reason)
            self.assertEqual(d.get("route_id"), 20 if t == 0 else None)
            self.assertNotIn("area_id", d)
        self.assertEqual(self.event(scan(1, r=4))["source"], "radio")

    def test_height(self):
        def height(t, z=53.5, error=0.3, verified=True, area=7):
            return self.report(row("height", t, area_id=area, verified=verified,
                                   msl_m=z, error_m=error))

        d = height(1)
        self.assertEqual((d["floor"], d["above_terrain_m"], d["error_m"]), (2, 3.5, 0.5))
        self.assertEqual(height(2, error=0.81)["reason"], "vertical_error")
        self.assertEqual(height(3, verified=False)["reason"], "unverified_context")
        self.assertEqual(height(4, area=8)["reason"], "unverified_context")
        self.assertNotIn("floor", height(5, z=51.75))
        self.assertEqual(height(6, z=49.75)["above_terrain_m"], -0.25)
        db = catalog()
        data = db["places"][0]["vertical"]
        data["floors"].append({"floor": 3, "msl_m": 54.5})
        self.site = Site(db)
        self.assertNotIn("floor", height(7))
        data["calibrated"] = False
        self.site = Site(db)
        self.assertNotIn("above_terrain_m", height(8))

    def test_learning_and_erasure(self):
        for control in ("training_revoke", "forget", "reset"):
            self.site = Site(catalog())
            self.assertEqual(self.report(training(1, 1))["reason"], "no_training_consent")
            self.event(row("training_grant", 3))
            delayed = training(2, 1, received_ms=4)
            self.assertEqual(self.report(delayed)["reason"], "no_training_consent")
            self.assertEqual(self.report(training(5, 1))["reason"], "staged")
            self.assertEqual(self.report(training(6, 1))["reason"], "unverified_or_repeated")
            self.assertEqual(self.report(training(7, 2))["reason"], "staged")
            self.assertEqual(self.event(scan(8, NEW))["type"], "tick")
            self.assertEqual(self.report(training(9, 3, "validate"))["reason"], "promoted")
            self.assertEqual(self.event(scan(9, NEW, r=10))["type"], "tick")
            e = self.event(scan(10, NEW))
            self.assertEqual((e["type"], e["area_id"]), ("candidate", 7))
            args = {"area_id": 7} if control == "forget" else {}
            self.assertEqual(self.event(row(control, 11, **args))["type"], "reset")
            self.assertEqual(self.event(scan(12, NEW))["type"], "tick")
            self.assertEqual(self.event(scan(13))["type"], "fix")
            self.assertEqual(self.report(training(14, 4))["reason"],
                             "staged" if control == "forget" else "no_training_consent")

    def test_refuse_bad_training(self):
        self.event(row("training_grant", 0))
        self.assertEqual(self.report(training(1, 1, verified=False))["reason"],
                         "unverified_or_repeated")
        self.report(training(2, 2))
        self.assertEqual(self.report(training(3, 3, "validate"))["reason"], "validation_failed")
        self.report(training(4, 4))
        self.report(training(5, 5))
        self.assertEqual(self.report(training(6, 6, "validate", NEW + OTHER))["reason"],
                         "training_conflict")
        self.assertEqual(self.event(scan(7, NEW))["type"], "tick")
        self.report(training(8, 7))
        self.event(row("training_revoke", 9))
        self.event(row("training_grant", 10))
        self.report(training(11, 8))
        self.assertEqual(self.report(training(12, 9, "validate"))["reason"], "validation_failed")

    def test_invalid_fields(self):
        for bad in [scan(True), scan(-1), scan(0, r=-1), scan(U64 + 1), scan(1, PAIR * 2),
                    scan(1, ["wifi_0123456789ab"]), scan(1, ["plain-name"]),
                    scan(1, [12]), scan(1, ["ble_" + "g" * 12] * 129),
                    training(1, 1, verified=1), training(1, 1, area_id=999),
                    row("training_grant", 0, 1), row("tick", 1, extra=42),
                    row("network", 1, vpn=False, roaming=False, rtt_ms=[1, 2, float("inf")]),
                    row("height", 1, area_id=7, verified=True, msl_m=1, error_m=-1)]:
            with self.subTest(bad=bad), self.assertRaises(ValueError):
                self.site.push(bad)
        for invalid in [{"places": [{}]}, {"places": [catalog()["places"][0]] * 2},
                        {"places": [{"area_id": True, "visits": []}]},
                        {"places": [{"area_id": 1, "visits": [{"visit_id": 1, "signals": NEW}] * 2}]}]:
            with self.assertRaises(ValueError):
                Site(invalid)

    def test_strict_json_and_redaction(self):
        for raw in [b'\xff', b'', b'{"type":"sensitive","type":"tick","measured_ms":0,"received_ms":0}',
                    b'{"type":"sensitive"}', b' ' * 65537, b'NaN', b'[' * 5000]:
            err = io.StringIO()
            stream = io.BytesIO(json.dumps(scan(0)).encode() + b"\r\n" + raw + b"\n")
            out = io.StringIO()
            with redirect_stderr(err):
                self.assertEqual(run(io.BytesIO(CATALOG.read_bytes()), stream, out), 1)
            self.assertEqual(err.getvalue(), "Invalid site input at line 2\n")
            self.assertEqual(json.loads(out.getvalue())["type"], "fix")

    def test_bom_at_start_only(self):
        raw = codecs.BOM_UTF8 + json.dumps(scan(0)).encode() + b"\r\n"
        db = codecs.BOM_UTF8 + CATALOG.read_bytes()
        out, err = io.StringIO(), io.StringIO()
        with redirect_stderr(err):
            self.assertEqual(run(io.BytesIO(db), io.BytesIO(raw * 2), out), 1)
        self.assertEqual(err.getvalue(), "Invalid site input at line 2\n")
        self.assertEqual(json.loads(out.getvalue())["type"], "fix")

    def test_cli(self):
        rows = [scan(5, r=7), row("network", 3, 7, rtt_ms=[12, 35, 40],
                                  vpn=False, roaming=False), scan(8, OTHER)]
        proc = subprocess.run(
            [sys.executable, "-B", str(HERE / "site_match.py"), str(CATALOG), "--report"],
            input="\n".join(map(json.dumps, rows)), text=True, capture_output=True, check=True)
        self.assertEqual([json.loads(s)["type"] for s in proc.stdout.splitlines()],
                         ["fix", "tick", "candidate"])
        self.assertNotIn("route_id", proc.stdout)
        self.assertEqual(json.loads(proc.stderr.splitlines()[1])["route_id"], 20)
        for private in PAIR + OTHER + ["rtt_ms", "signals"]:
            self.assertNotIn(private, proc.stdout + proc.stderr)


if __name__ == "__main__":
    unittest.main()
