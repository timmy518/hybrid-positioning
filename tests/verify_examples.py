"""Verify the published recordings and the documented end-to-end pipelines offline."""
import json
import math
from pathlib import Path
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
EXT = ".exe" if sys.platform == "win32" else ""
BIN = Path(sys.argv[1] if len(sys.argv) > 1 else "target/release").resolve()
CLI, SOLVE = [BIN / (name + EXT) for name in ("hp-replay", "hp-solve")]
EVAL = [sys.executable, "-B", "tools/evaluation/hp_eval.py"]
SITE = [sys.executable, "-B", "tools/site/site_match.py", "tools/site/synthetic.json", "--report"]


def run(*args, data=b""):
    return subprocess.run(args, cwd=ROOT, input=data, capture_output=True, check=True)


def read(data):
    return [json.loads(line) for line in data.splitlines()]


def equal(expected, actual, name):
    if isinstance(expected, dict):
        if not isinstance(actual, dict) or actual.keys() != expected.keys():
            raise AssertionError(f"{name}: different keys")
        for k in expected:
            equal(expected[k], actual[k], f"{name}.{k}")
    elif isinstance(expected, float) and type(actual) in (float, int):
        if not math.isclose(expected, actual, rel_tol=1e-12, abs_tol=1e-9):
            raise AssertionError(f"{name}: {expected} != {actual}")
    elif type(expected) is not type(actual) or expected != actual:
        raise AssertionError(f"{name}: {expected} != {actual}")


def recordings():
    base = ROOT / "examples"
    names = {p.name for p in (base / "replay").glob("*.jsonl")}
    assert len(names) >= 8 and names == {p.name for p in (base / "expected").glob("*.jsonl")}
    count = 0
    for name in sorted(names):
        options = ["--confirm-speed-mps", "4"] if name == "controls.jsonl" else []
        records = (base / "replay" / name).read_bytes()
        expected = read((base / "expected" / name).read_bytes())
        actual = read(run(CLI, *options, "-", data=records).stdout)
        assert len(expected) == len(actual) == len(records.splitlines()) > 0, name
        for i, (ref, output) in enumerate(zip(expected, actual), 1):
            equal(ref, output, f"{name} line {i}")
            if output["state"] == "disabled":
                assert all(output[k] is None for k in ("xyz", "position", "local", "relative_height"))
                assert output["vertical"]["msl_m"] is None
            count += 1
    print(f"Matched {count} decisions across {len(names)} synthetic recordings")


def site():
    doc = (ROOT / "docs/site.md").read_text(encoding="utf-8")
    lines = [line for line in doc.splitlines() if line.startswith("{")]
    stream = run(*SITE, data="\n".join(lines).encode("utf-8"))
    report = read(stream.stderr)
    results = read(run(CLI, "-", data=stream.stdout).stdout)
    assert [r["reason"] for r in results] == ["candidate", "fix", "tick", "tick", "conflict"]
    assert results[0]["position"] is None and results[0]["area_id"] == 8
    assert report[2]["route_id"] == 20 and results[2]["position"] == results[1]["position"]
    assert report[3]["floor"] == 2 and results[3]["vertical"]["msl_m"] is None
    assert results[4]["state"] == "held" and results[4]["position"] is None
    print("Verified radio, route, floor and conflict handling")


def solvers():
    cases = [("satellite", ["1000", "1042", "20"], "satellite", 50.0),
             ("range", ["2300", "2389", "20", "37", "127", "70"], "radio", 52.0)]
    for case, args, source, msl in cases:
        samples = (ROOT / "crates/solvers/fixtures" / (case + ".txt")).read_bytes()
        event = run(SOLVE, case, *args, data=samples).stdout
        out = json.loads(run(CLI, "-", data=event).stdout)
        assert out["source"] == source and out["state"] == "confirmed"
        assert abs(out["position"]["msl_m"] - msl) < 0.00001
        assert out["xyz"]["z_m"] == 0.0
        args[2] = "-"
        event = run(SOLVE, case, *args, data=samples).stdout
        out = json.loads(run(CLI, "-", data=event).stdout)
        assert out["position"]["msl_m"] is None and out["vertical"]["state"] == "unknown"
    print("Verified both solvers with and without geoid input")


def guide_sample(heading, language):
    guide = (ROOT / "docs/evaluation.md").read_text(encoding="utf-8")
    section = guide.split(heading + "\n", 1)[1].split("\n##", 1)[0]
    return section.split("```" + language + "\n", 1)[1].split("```", 1)[0].encode("utf-8")


def delivery_timing():
    command = [sys.executable, "-B", "tools/evaluation/timing.py", "--replay", CLI]
    with tempfile.TemporaryDirectory() as work:
        clocks = Path(work) / "clocks.jsonl"
        clocks.write_bytes(guide_sample("### Optional private clock log", "jsonl"))
        report = json.loads(run(*command, "examples/replay/parking.jsonl", "--clock-log", clocks).stdout)
        assert report["clock_log_checked"] and report["delivery_ms"]["p95"] == 10000
        assert report["reordered_rows"] == 2 and report["changed_outcomes"] == 1
        assert report["first_changed_line"] == 2
        assert report["recorded_delivery"]["reasons"]["stale"] == 1
        assert report["retrospective_zero_delay"]["reasons"]["fix"] == 2
    for name, reason in (("arrival", "before_reset"), ("privacy", "disabled")):
        report = json.loads(run(*command, "examples/replay/" + name + ".jsonl").stdout)
        assert report["protected_observations"] == 1
        for timing in ("recorded_delivery", "retrospective_zero_delay"):
            assert report[timing]["reasons"][reason] == 1
    print("Verified delayed delivery, nanosecond timing and control boundaries")


def evaluation():
    with tempfile.TemporaryDirectory() as work:
        csv, events, result, ref = [Path(work) / name for name in ("test.csv", "events", "result", "ref")]
        csv.write_bytes(guide_sample("## Convert a recording", "csv"))
        ref.write_bytes(guide_sample("## Evaluate against independent references", "jsonl"))
        events.write_bytes(run(*EVAL, "csv", csv).stdout)
        result.write_bytes(run(CLI, events).stdout)
        same = json.loads(run(*EVAL, "diff", result, result).stdout)
        assert same["changed_rows"] == 0 and same["v2_fields_compared_rows"] == 5
        metrics = json.loads(run(*EVAL, "metrics", result, ref, "--horizontal-m", "10", "--vertical-m", "3").stdout)
        assert metrics["horizontal"]["outputs"] == 2 and metrics["vertical"]["outputs"] == 1
        assert metrics["horizontal"]["p95_m"] == metrics["vertical"]["p95_m"] == 0.0
        trials = json.loads(run(*EVAL, "outages", events, "--start-ms", "2000", "--replay", CLI).stdout)["trials"]
        assert [trial["duration_s"] for trial in trials] == [10, 30, 60, 300, 600, 1800]
        assert trials[0]["return_ms"] == 100 and trials[-1]["return_ms"] is None
        assert not trials[-1]["spans_window"]
    full = json.loads(run(sys.executable, "-B", "tools/evaluation/continuity.py", "--replay", CLI).stdout)
    assert len(full["trials"]) == 6 and all(t["spans_window"] for t in full["trials"])
    print("Verified conversion, diff, reference metrics and six full-length outage scenarios")


if __name__ == "__main__":
    if not __debug__:
        raise SystemExit("Run this test without Python optimization")
    recordings()
    site()
    solvers()
    evaluation()
    delivery_timing()
