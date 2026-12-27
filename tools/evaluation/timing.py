"""Compare recorded delivery with a private, explicitly retrospective replay."""

import argparse
from collections import Counter
from pathlib import Path
import re
import sys

import hp_eval as hp

BARRIERS = {"revoke", "grant", "reset", "conflict", "vertical_conflict"}
NS_PER_MS = 1_000_000


def nanoseconds(value, signed=False):
    hp.check(isinstance(value, str) and re.fullmatch(r"0|-?[1-9][0-9]{0,19}", value))
    n = int(value)
    if signed:
        hp.check(-(2 ** 63) <= n < 2 ** 63)
        return n
    return hp.uint(n)


def clock_log(lines, events):
    """Verify a private, single-epoch timing log before any replay is launched."""
    lines = iter(lines)
    header = hp.parse(next(lines, ""))
    hp.check(header.keys() == {"version", "device_slot", "boot", "clock", "uncertainty_ns",
                               "utc_offset_ns", "calibration", "map"})
    hp.check(hp.uint(header["version"]) == 1)
    hp.check(header["clock"] in ("elapsed_realtime", "continuous", "monotonic"))
    for key in ("device_slot", "boot"):
        hp.check(hp.uint(header[key], 32) > 0)
    for key in ("calibration", "map"):
        if header[key] is not None:
            hp.uint(header[key], 32)
    for key in ("uncertainty_ns", "utc_offset_ns"):
        if header[key] is not None:
            nanoseconds(header[key], signed=key == "utc_offset_ns")

    times = []
    for i, event in enumerate(events, 1):
        row = hp.parse(next(lines, ""))
        hp.check(row.keys() == {"line", "measured_ns", "received_ns"})
        hp.indexed(row, i)
        measured, received = (nanoseconds(row[k]) for k in ("measured_ns", "received_ns"))
        hp.check((measured // NS_PER_MS, received // NS_PER_MS) ==
                 (event["measured_ms"], event["received_ms"]), f"line {i}: clock mismatch")
        times.append((measured, received))
    hp.check(next(lines, None) is None, "extra clock rows")
    return times


def timeline(events, clocks):
    """Retain delivery times for controls, disabled rows and late boundary crossings."""
    hp.check(events and len(events) == len(clocks), "expected a nonempty aligned session")
    order = []
    delayed = []
    previous = 0
    boundary_ms = None
    enabled = True
    preserved = 0
    for index, (row, (measured, received)) in enumerate(zip(events, clocks)):
        kind = row["type"]
        hp.check(received >= max(measured, previous), f"line {index + 1}: invalid time order")
        previous = received
        at = received
        if kind in BARRIERS:
            hp.check(measured == received, f"line {index + 1}: control must use current time")
            boundary_ms = row["received_ms"]
            if kind in ("grant", "revoke"):
                enabled = kind == "grant"
        elif kind != "tick":
            if not enabled or (boundary_ms is not None and row["measured_ms"] <= boundary_ms):
                preserved += 1
            else:
                delayed.append(received - measured)
                at = measured
        order.append((at, index))

    # Ties use original file order. Since an adjusted time must follow the
    # latest barrier and cannot exceed receipt, no row can cross a control.
    order.sort()
    indices = [i for _, i in order]
    hypothetical = [dict(events[i], received_ms=at // NS_PER_MS) for at, i in order]
    return indices, hypothetical, delayed, preserved


def outcomes(outputs):
    return dict(reasons=Counter(d["reason"] for d in outputs),
                horizontal=sum(d["position"] is not None for d in outputs),
                absolute_height=sum(d["vertical"]["msl_m"] is not None for d in outputs),
                xyz=sum(d["xyz"] is not None for d in outputs))


def signature(row):
    z = row["vertical"]
    return (row["state"], row["reason"], z["state"], z["reason"],
            row["xyz"] is not None, z["msl_m"] is not None)


def compare(events, replay, mode="independent", clocks=None):
    fine = clocks is not None
    if not fine:
        clocks = [(e["measured_ms"] * NS_PER_MS, e["received_ms"] * NS_PER_MS) for e in events]
    indices, ideal, delays, preserved = timeline(events, clocks)

    def run(inputs):
        outputs = replay(inputs, mode)
        for _, d in hp.aligned(inputs, outputs):
            hp.check(d["schema"] == 2 and d["mode"] == mode, "unexpected replay mode or format")
            hp.check(d["core_version"] == outputs[0]["core_version"] and
                     d["policy"] == outputs[0]["policy"], "replay settings changed")
        return outputs

    live = run(events)
    later = run(ideal)
    hp.check(live[0]["core_version"] == later[0]["core_version"] and
             live[0]["policy"] == later[0]["policy"], "replay settings changed")
    changed = [i + 1 for i, result in zip(indices, later)
               if signature(live[i]) != signature(result)]
    delays.sort()

    def percentile(p):
        if delays:
            return delays[(len(delays) * p + 99) // 100 - 1] / NS_PER_MS

    return dict(rows=len(events), mode=mode, core_version=live[0]["core_version"],
                clock_log_checked=fine, eligible_observations=len(delays),
                protected_observations=preserved,
                delivery_ms=dict(p50=percentile(50), p95=percentile(95), maximum=percentile(100)),
                reordered_rows=sum(i != j for i, j in enumerate(indices)),
                changed_outcomes=len(changed), first_changed_line=min(changed, default=None),
                recorded_delivery=outcomes(live), retrospective_zero_delay=outcomes(later))


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("input", type=Path)
    parser.add_argument("--replay", type=Path, required=True)
    parser.add_argument("--clock-log", type=Path)
    parser.add_argument("--mode", choices=("independent", "device_gnss", "system"),
                        default="independent")
    args = parser.parse_args(argv)
    try:
        events = hp.read(args.input, hp.event)
        clocks = None
        if args.clock_log is not None:
            with args.clock_log.open(encoding="utf-8-sig") as f:
                clocks = clock_log(f, events)
        result = compare(events, hp.replay_with(args.replay), args.mode, clocks)
        print(hp.encode(result))
        return 0
    except hp.Invalid as e:
        print(f"timing: {e}", file=sys.stderr)
    except (OSError, ValueError, KeyError, TypeError, OverflowError, RecursionError):
        print("timing: invalid input, clock log or replay output", file=sys.stderr)
    return 1


if __name__ == "__main__":
    sys.exit(main())
