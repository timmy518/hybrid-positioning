"""Offline conversion, replay comparison and evaluation. See docs/evaluation.md."""

import argparse
from collections import Counter
import csv
import json
import math
from pathlib import Path
import subprocess
import sys


SOURCES = ("verified", "satellite", "radio", "device_gnss", "system", "inertial", "barometer")
DURATIONS = (10, 30, 60, 300, 600, 1800)
TIMES = ("measured_ms", "received_ms")
FIELDS = {
    "fix": ("latitude_deg", "longitude_deg", "horizontal_error_m"),
    "motion": ("east_m", "north_m", "error_m"),
    "travel": ("distance_m", "heading_deg", "distance_error_m", "heading_error_deg"),
    "steps": ("count", "step_m", "heading_deg", "step_error_m", "heading_error_deg"),
    "pressure": ("pressure_pa",),
    "altitude": ("msl_m",),
    "climb": ("up_m", "error_m"),
    "candidate": ("area_id",),
    **{t: () for t in ("tick", "reset", "revoke", "grant", "conflict", "vertical_conflict")},
}
OPTIONAL = {
    "fix": ("msl_m", "vertical_error_m"),
    "pressure": ("pressure_error_pa",),
    "altitude": ("vertical_error_m",),
}


class Invalid(Exception):
    """Only fixed diagnostics and row numbers are safe to print."""


def check(ok, message="invalid fields or values"):
    if not ok:
        raise Invalid(message)


def uint(n, bits=64):
    check(type(n) is int and 0 <= n < 2 ** bits)
    return n


def number(n):
    check(type(n) in (float, int) and math.isfinite(n))
    return n


def coordinates(row):
    lat, lon = number(row["latitude_deg"]), number(row["longitude_deg"])
    check(abs(lat) <= 90 and abs(lon) <= 180)
    return lat, lon


def unique(items):
    result = dict(items)
    check(len(result) == len(items), "duplicate key")
    return result


def reject_constant(_):
    raise Invalid("non-finite number")


def parse(line):
    check(len(line.rstrip("\r\n").encode("utf-8")) <= 65536, "oversized row")
    row = json.loads(line, object_pairs_hook=unique, parse_constant=reject_constant,
                     parse_float=lambda s: number(float(s)))
    check(isinstance(row, dict))
    return row


def rows(lines, validate):
    result = []
    for i, line in enumerate(lines, 1):
        try:
            row = parse(line)
            for key in TIMES:
                uint(row[key])
            validate(row, i)
            result.append(row)
        except Invalid as e:
            raise Invalid(f"line {i}: {e}") from None
        except (ValueError, KeyError, TypeError, OverflowError, RecursionError):
            raise Invalid(f"line {i}: invalid JSON or fields") from None
    return result


def event(row, _):
    kind = row["type"]
    check(uint(row.get("schema", 1)) in (1, 2))
    check(row.get("source", "verified") in SOURCES)
    required, optional = FIELDS[kind], OPTIONAL.get(kind, ())
    check(row.keys() <= {"schema", "type", "source", *TIMES, *required, *optional})
    for key in required:
        if key in ("area_id", "count"):
            uint(row[key], 32)
        else:
            number(row[key])
    for key in optional:
        if row.get(key) is not None:
            number(row[key])


def from_csv(lines):
    reader = csv.reader(lines, strict=True)
    header = next(reader, [])
    scale = {"measured_ms": 1, "measured_us": 1000, "measured_ns": 1000000}
    clocks = [k for k in header if k in scale]
    check(len(clocks) == 1, "expected measured_ms, measured_us or measured_ns")
    measured = clocks[0]
    received = measured.replace("measured", "received")
    columns = {"type", "source", measured, received}
    numeric = set().union(*FIELDS.values(), *OPTIONAL.values(), {"pressure_hpa"})
    check(columns <= set(header) <= columns | numeric and len(set(header)) == len(header),
          "missing, unknown or duplicate CSV columns")
    last = 0
    for fields in reader:
        try:
            check(len(fields) == len(header))
            data = dict(zip(header, (v.strip() for v in fields)))
            t, r = data[measured], data[received]
            check(t.isascii() and t.isdecimal() and r.isascii() and r.isdecimal(),
                  "both recorded timestamps are required")
            t, r = uint(int(t)), uint(int(r))
            check(r >= max(last, t), "invalid receipt order")
            last = r
            row = dict(schema=2, type=data["type"], measured_ms=t // scale[measured],
                       received_ms=r // scale[measured])
            if data["source"] or FIELDS[row["type"]]:
                row["source"] = data["source"]
            for key in sorted(numeric):
                if data.get(key):
                    row[key] = int(data[key]) if key in ("area_id", "count") else float(data[key])
            if "pressure_hpa" in row:
                check("pressure_pa" not in row)
                row["pressure_pa"] = row.pop("pressure_hpa") * 100
            event(row, None)
            for key in ("horizontal_error_m", "vertical_error_m", "pressure_error_pa", "error_m"):
                check(row.get(key, 0) >= 0)
            if row["type"] == "fix":
                coordinates(row)
                check("vertical_error_m" not in row or "msl_m" in row)
            yield row
        except Invalid as e:
            raise Invalid(f"CSV line {reader.line_num}: {e}") from None
        except (ValueError, KeyError, OverflowError):
            raise Invalid(f"CSV line {reader.line_num}: invalid type or value") from None


def gnsslogger(lines):
    # Never infer delivery from the fix clock or turn ellipsoid height into MSL.
    names = None
    writer = csv.writer(sys.stdout, lineterminator="\n")
    writer.writerow(("type", "source", "measured_ns", "received_ns", *FIELDS["fix"]))
    count = 0
    for i, line in enumerate(lines, 1):
        if not line.startswith(("# Fix,", "Fix,")):
            continue
        try:
            fields = next(csv.reader([line], strict=True))
            if line.startswith("#"):
                names = [s.strip() for s in fields[1:]]
                check(len(set(names)) == len(names))
                continue
            check(names is not None and len(fields) == len(names) + 1)
            data = dict(zip(names, fields[1:]))
            provider = data["Provider"].strip().lower()
            check(provider and data.get("MockLocation", "0").strip().lower() in ("0", "false"))
            source = "device_gnss" if provider == "gps" else "system"
            t = data["elapsedRealtimeNanos"].strip()
            check(t.isascii() and t.isdecimal())
            lat = number(float(data["LatitudeDegrees"]))
            lon = number(float(data["LongitudeDegrees"]))
            error = number(float(data["AccuracyMeters"]))
            check(abs(lat) <= 90 and abs(lon) <= 180 and error >= 0)
            writer.writerow(("fix", source, uint(int(t)), "", lat, lon, error))
            count += 1
        except (ValueError, KeyError, Invalid, csv.Error):
            raise Invalid(f"line {i}: invalid, mock or unsupported Fix") from None
    check(count, "no Fix rows")
    print("Missing receipt times: fill received_ns from recorded deliveries before replay.",
          file=sys.stderr)


def aligned(left, right):
    check(len(left) == len(right), "different row counts")
    for i, (a, b) in enumerate(zip(left, right), 1):
        check(all(a[k] == b[k] for k in TIMES), f"line {i}: event timestamps differ")
        yield a, b


def indexed(row, i):
    check(uint(row["line"]) == i, "wrong line index")


def decision(row, i):
    indexed(row, i)
    check(uint(row["schema"]) in (1, 2))
    check(all(isinstance(row[k], str) for k in ("state", "reason")))
    check(row["state"] in ("confirmed", "estimated", "unknown", "relative", "held",
                           "disabled", "candidate"))
    p = row["position"]
    check((p is not None) == (row["state"] in ("confirmed", "estimated")))
    if p is not None:
        coordinates(p)
        if p.get("msl_m") is not None:
            number(p["msl_m"])
        if p.get("horizontal_error_m") is not None:
            check(number(p["horizontal_error_m"]) >= 0)
    if row["schema"] == 2:
        z = row["vertical"]
        check(isinstance(z, dict))
        if z["msl_m"] is not None:
            number(z["msl_m"])
        if z.get("error_m") is not None:
            check(number(z["error_m"]) >= 0)


def diff(left, right):
    common = ("state", "reason", "position", "relative", "relative_height")
    extended = ("source", "mode", "vertical", "local", "area_id", "synchronized")
    counts = Counter()
    changed = new_fields_skipped = 0
    first = None
    for i, (a, b) in enumerate(aligned(left, right), 1):
        keys = common
        if a["schema"] == b["schema"] == 2:
            keys += extended
            if "xyz" in a or "xyz" in b:
                keys += ("xyz",)
        else:
            new_fields_skipped += 1
        check(all(k in a and k in b for k in keys), f"line {i}: incomplete decision")
        changes = [k for k in keys if a[k] != b[k]]
        if changes:
            changed += 1
            first = first or i
            counts.update(changes)
    return dict(rows=len(left), changed_rows=changed, first_changed_line=first,
                changed_by_field=counts, v2_fields_compared_rows=len(left) - new_fields_skipped)


def reference(row, i):
    indexed(row, i)
    check(row["source"] == "independent", "independent reference required")
    check(row.keys() <= {"line", *TIMES, "source", "latitude_deg", "longitude_deg", "msl_m"})
    if row.get("latitude_deg") is not None or row.get("longitude_deg") is not None:
        coordinates(row)
    if row.get("msl_m") is not None:
        number(row["msl_m"])


def distance(a, b):
    lat, lon = map(math.radians, coordinates(a))
    lat2, lon2 = map(math.radians, coordinates(b))
    h = (math.sin((lat2 - lat) / 2) ** 2
         + math.cos(lat) * math.cos(lat2) * math.sin((lon2 - lon) / 2) ** 2)
    return 2 * 6371008.8 * math.asin(math.sqrt(min(1, h)))


def ratio(a, b):
    return a / b if b else None


class Metric:
    def __init__(self, limit):
        check(number(limit) >= 0, "threshold must be nonnegative")
        self.limit = limit
        self.errors = []
        self.total = self.bounded = self.inside = 0

    def add(self, error, bound):
        self.total += 1
        if error is not None:
            self.errors.append(number(error))
            if bound is not None:
                self.bounded += 1
                self.inside += error <= bound

    def report(self):
        errors = sorted(self.errors)
        n = len(errors)
        false = sum(e > self.limit for e in errors)

        def percentile(p):
            if n:
                lo, rem = divmod((n - 1) * p, 100)
                if rem == 0:
                    return errors[lo]
                return errors[lo] + (errors[lo + 1] - errors[lo]) * (rem / 100)

        return dict(threshold_m=self.limit, reference_rows=self.total, outputs=n,
                    coverage=ratio(n, self.total), false_outputs=false,
                    false_output_fraction=ratio(false, n), p50_m=percentile(50),
                    p95_m=percentile(95), bounded_outputs=self.bounded,
                    inside_bound=self.inside, empirical_coverage=ratio(self.inside, self.bounded))


def metrics(results, truth, horizontal_m, vertical_m):
    xy, z = Metric(horizontal_m), Metric(vertical_m)
    for row, ref in aligned(results, truth):
        p = row["position"] or {}
        if ref.get("latitude_deg") is not None:
            xy.add(distance(p, ref) if p else None, p.get("horizontal_error_m"))
        if ref.get("msl_m") is not None:
            height = row["vertical"] if row["schema"] == 2 else p
            value = height.get("msl_m")
            z.add(abs(value - ref["msl_m"]) if value is not None else None,
                  height.get("error_m") if row["schema"] == 2 else None)
    return dict(rows=len(results), horizontal=xy.report(), vertical=z.report())


def masked(events, start, end, source):
    check(source in ("satellite", "device_gnss"), "unsupported outage source")
    check(uint(start) < uint(end), "invalid window")
    last = 0
    for i, row in enumerate(events, 1):
        now = row["received_ms"]
        check(now >= last, f"line {i}: receipts out of order")
        last = now
        if (start <= now < end and row.get("source") == source
                and row["type"] in ("fix", "altitude")):
            yield dict(type="tick", measured_ms=row["measured_ms"], received_ms=now)
        else:
            yield row


def outage(events, start, seconds, source, replay):
    end = start + seconds * 1000
    inputs = list(masked(events, start, end, source))
    dropped = sum(a["type"] != b["type"] for a, b in zip(events, inputs))
    mode = "device_gnss" if source == "device_gnss" else "independent"
    results = replay(inputs, mode)
    total = available = 0
    missing = recovered = None
    for row, out in aligned(inputs, results):
        now = row["received_ms"]
        check(out["schema"] == 2 and out.get("mode") == mode,
              "expected schema 2 replay in requested mode")
        if start <= now < end:
            total += 1
            if out["position"] is not None:
                available += 1
            elif missing is None:
                missing = now - start
        if (dropped and recovered is None and now >= end and end <= row["measured_ms"] <= now
                and row["type"] == "fix" and row.get("source") == source
                and out.get("source") == source and out["state"] == "confirmed"
                and out["reason"] == "fix" and out["position"] is not None):
            recovered = now - end
    spans = bool(events and events[0]["received_ms"] <= start and events[-1]["received_ms"] >= end)
    return dict(duration_s=seconds, dropped=dropped, window_rows=total, outputs=available,
                coverage=ratio(available, total), first_missing_ms=missing,
                return_ms=recovered, spans_window=spans)


def encode(row):
    return json.dumps(row, allow_nan=False, separators=(",", ":"))


def replay_with(executable):
    def replay(inputs, mode):
        payload = "".join(encode(row) + "\n" for row in inputs)
        result = subprocess.run([str(executable.resolve()), "--mode", mode, "-"],
                                input=payload.encode(), stdout=subprocess.PIPE,
                                stderr=subprocess.DEVNULL, check=False)
        check(result.returncode == 0, "hp-replay failed, check events and binary version")
        return rows(result.stdout.decode().splitlines(), decision)

    return replay


def read(path, validate):
    with path.open(encoding="utf-8-sig") as file:
        return rows(file, validate)


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    for name, help_text in (
        ("csv", "convert recorded CSV events to schema 2 JSONL"),
        ("gnsslogger", "extract Fix CSV with receipt times left blank"),
        ("diff", "compare aligned replay decisions"),
        ("metrics", "evaluate decisions against independent reference JSONL"),
        ("mask", "replace selected observations with ticks in one interval"),
        ("outages", "run six outage trials with a local hp-replay executable"),
    ):
        cmd = commands.add_parser(name, help=help_text)
        cmd.add_argument("input", type=Path)
        if name == "diff":
            cmd.add_argument("candidate", type=Path)
        if name == "metrics":
            cmd.add_argument("reference", type=Path)
            cmd.add_argument("--horizontal-m", type=float, required=True)
            cmd.add_argument("--vertical-m", type=float, required=True)
        if name in ("mask", "outages"):
            cmd.add_argument("--start-ms", type=int, required=True)
            cmd.add_argument("--source", choices=("satellite", "device_gnss"), default="satellite")
            if name == "mask":
                cmd.add_argument("--seconds", type=int, required=True)
            else:
                cmd.add_argument("--replay", type=Path, required=True)
    args = parser.parse_args(argv)
    try:
        if args.command in ("csv", "gnsslogger"):
            with args.input.open(encoding="utf-8-sig", newline="") as file:
                if args.command == "gnsslogger":
                    gnsslogger(file)
                else:
                    for row in from_csv(file):
                        print(encode(row))
        elif args.command == "diff":
            print(encode(diff(read(args.input, decision), read(args.candidate, decision))))
        elif args.command == "metrics":
            print(encode(metrics(read(args.input, decision), read(args.reference, reference),
                                 args.horizontal_m, args.vertical_m)))
        else:
            events = read(args.input, event)
            if args.command == "mask":
                check(args.seconds > 0, "duration must be positive")
                for row in masked(events, args.start_ms, args.start_ms + args.seconds * 1000,
                                  args.source):
                    print(encode(row))
            else:
                replay = replay_with(args.replay)
                trials = [outage(events, args.start_ms, s, args.source, replay) for s in DURATIONS]
                print(encode(dict(source=args.source, trials=trials)))
        return 0
    except Invalid as e:
        print(f"evaluation: {e}", file=sys.stderr)
    except (csv.Error, ValueError, OverflowError, OSError):
        print("evaluation: invalid input or file operation failed", file=sys.stderr)
    return 1


if __name__ == "__main__":
    sys.exit(main())
