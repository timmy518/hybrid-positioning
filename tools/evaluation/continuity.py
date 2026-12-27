"""End-to-end synthetic outage check. No user recording, clock or device is read."""
import argparse
import json
import math
from pathlib import Path

from hp_eval import DURATIONS, Metric, distance, outage, replay_with

START = 1001
LIMIT_M = 2.5
AGE_MS = 5000


def truth(seconds):
    # The reference follows the equator at 1 m/s. The engine projects measured
    # increments in a tangent plane. Reference positions use the exact arc.
    return dict(latitude_deg=0.0, longitude_deg=math.degrees(seconds / 6378137.0))


def recording():
    events = [dict(type="fix", source="satellite", measured_ms=0, received_ms=0,
                   horizontal_error_m=2.0, **truth(0))]
    for second in range(1, max(DURATIONS) + 4):
        t = second * 1000
        events.append(dict(type="motion", source="inertial", measured_ms=t, received_ms=t,
                           east_m=1.02, north_m=0.0, error_m=0.05))
        events.append(dict(type="fix", source="satellite", measured_ms=t + 1, received_ms=t + 51,
                           horizontal_error_m=2.0, **truth(second)))
    return events


def trial(cli, events, seconds):
    end = START + seconds * 1000
    tracked = Metric(LIMIT_M)
    cached = Metric(LIMIT_M)

    def score(inputs, mode):
        decisions = cli(inputs, mode)
        last = None
        for row, output in zip(inputs, decisions):
            if row["type"] == "fix":
                last = row
            now = row["received_ms"]
            if START <= now < end:
                ref = truth(row["measured_ms"] // 1000)
                point = output["position"]
                tracked.add(distance(point, ref) if point else None,
                            point["horizontal_error_m"] if point else None)
                available = last and now - last["measured_ms"] <= AGE_MS
                cached.add(distance(last, ref) if available else None,
                           last["horizontal_error_m"] if available else None)
        return decisions

    result = outage(events, START, seconds, "satellite", score)
    result.update(engine=tracked.report(), last_fix_5s=cached.report())
    expected_missing = None if seconds == 10 else 30051 - START
    if not (result["spans_window"] and result["dropped"] == seconds
            and result["window_rows"] == seconds * 2 and result["return_ms"] == 50
            and result["first_missing_ms"] == expected_missing
            and result["outputs"] == min(2 * seconds, 58)
            and result["engine"]["false_outputs"] == 0
            and result["last_fix_5s"]["false_outputs"] > 0):
        raise AssertionError(f"unexpected timing or output for {seconds} s trial: {result}")
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--replay", required=True, type=Path)
    args = parser.parse_args()
    cli = replay_with(args.replay)
    events = recording()
    results = [trial(cli, events, duration) for duration in DURATIONS]
    print(json.dumps(dict(synthetic=True, trials=results), allow_nan=False, indent=2))


if __name__ == "__main__":
    main()
