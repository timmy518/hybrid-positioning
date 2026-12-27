"""Optional offline site matcher. See docs/site.md for trust boundaries."""

import argparse
import codecs
import json
import math
import re
import sys

U64 = (1 << 64) - 1
U32 = (1 << 32) - 1
TOKEN = re.compile(r"(wifi|cell|ble)_[g-z][a-z]{11}")
CONTROLS = {"training_grant", "training_revoke", "forget", "reset", "tick"}


def check(condition):
    if not condition:
        raise ValueError("invalid site data")


def fields(obj, required, optional=""):
    keys = set(required.split())
    check(type(obj) is dict and keys <= obj.keys() <= keys.union(optional.split()))


def integer(value, low=0, high=U64):
    check(type(value) is int and low <= value <= high)
    return value


def number(value, low, high):
    check(type(value) in (int, float) and low <= value <= high and math.isfinite(value))
    return value


def flag(value):
    check(type(value) is bool)
    return value


def items(seq, minimum=0, maximum=128):
    check(type(seq) is list and minimum <= len(seq) <= maximum)
    return seq


def signature(seq):
    tokens = items(seq)
    check(all(type(t) is str and TOKEN.fullmatch(t) for t in tokens))
    result = frozenset(tokens)
    check(len(result) == len(tokens))
    return result


def corroborated(tokens):
    return len({t.split("_")[0] for t in tokens}) >= 2


def rtts(values):
    return tuple(number(v, 0.01, 60000) for v in items(values, 3, 3))


def calibration(data):
    fields(data, "calibrated error_m", "floors terrain_msl_m")
    flag(data["calibrated"])
    number(data["error_m"], 0.001, 10000)
    if "terrain_msl_m" in data:
        number(data["terrain_msl_m"], -12000, 12000)
    floors = {}
    for level in items(data.get("floors", []), 0, 512):
        fields(level, "floor msl_m")
        label = integer(level["floor"], -500, 500)
        check(label not in floors)
        floors[label] = number(level["msl_m"], -12000, 12000)
    check(floors or "terrain_msl_m" in data)
    return dict(data, floors=floors)


def reviewed_anchor(data):
    fields(data, "reviewed latitude_deg longitude_deg horizontal_error_m")
    lat = number(data["latitude_deg"], -90, 90)
    lon = number(data["longitude_deg"], -180, 180)
    error = number(data["horizontal_error_m"], 0.001, 100000)
    if flag(data["reviewed"]) and error <= 50:
        return dict(latitude_deg=lat, longitude_deg=lon, horizontal_error_m=error)
    return None


def visits(records):
    seen = set()
    result = []
    for record in items(records, 0, 32):
        fields(record, "visit_id signals")
        visit = integer(record["visit_id"], 1)
        check(visit not in seen)
        seen.add(visit)
        signals = signature(record["signals"])
        check(signals)
        result.append(signals)
    return result


def route_hint(routes, measured, vpn, roaming):
    if vpn or roaming:
        return {"reason": "vpn_or_roaming"}
    scores = sorted(
        (sum(abs(a - b) for a, b in zip(measured, ref)) / 3, route)
        for route, ref in routes.items()
    )
    if not scores or scores[0][0] > 10:
        return {"reason": "no_route_match"}
    if len(scores) > 1 and scores[1][0] - scores[0][0] <= 5:
        return {"reason": "ambiguous_route"}
    return {"reason": "comparison_only", "route_id": scores[0][1]}


def vertical_hint(data, z, error, verified):
    if not verified or not data or not data["calibrated"]:
        return {"reason": "unverified_context"}
    bound = error + data["error_m"]
    if bound > 1:
        return {"reason": "vertical_error"}
    result = {"error_m": bound}
    if "terrain_msl_m" in data:
        result["above_terrain_m"] = z - data["terrain_msl_m"]
    # The full error interval must fit one band and touch no other band.
    distances = {k: abs(z - h) for k, h in data["floors"].items()}
    possible = [k for k, d in distances.items() if d <= 1.25 + bound]
    if len(possible) == 1 and distances[possible[0]] + bound <= 1.25:
        result.update(reason="floor_match", floor=possible[0])
    elif distances:
        result.update(reason="uncertain_floor")
    else:
        result.update(reason="terrain_only")
    return result


class Site:
    """One local catalog, device and monotonic epoch. No storage or network."""

    def __init__(self, catalog):
        fields(catalog, "places", "routes")
        self.places = {}
        self.anchors = {}
        self.heights = {}
        self.routes = {}
        for place in items(catalog["places"], 0, 512):
            fields(place, "area_id visits", "anchor vertical")
            area = integer(place["area_id"], 1, U32)
            check(area not in self.places)
            self.places[area] = visits(place["visits"])
            if "anchor" in place:
                self.anchors[area] = reviewed_anchor(place["anchor"])
            if "vertical" in place:
                self.heights[area] = calibration(place["vertical"])
        for route in items(catalog.get("routes", [])):
            fields(route, "route_id rtt_ms")
            key = integer(route["route_id"], 1, U32)
            check(key not in self.routes)
            self.routes[key] = rtts(route["rtt_ms"])
        self.received = 0
        self.boundary = -1
        self.last = {}
        self._clear_training()

    def _clear_training(self):
        self.last.pop("training", None)
        self.consent = False
        self.training_boundary = -1
        self.pending = {}
        self.learned = {}
        self.last_visit = {}

    def _rivals(self, tokens, area):
        return any(
            tokens & ref
            for other, records in self.places.items() if other != area
            for ref in records
        ) or any(tokens & ref for other, (_, ref) in self.learned.items() if other != area)

    def _learn(self, kind, area, visit, tokens, verified):
        if not verified or visit <= self.last_visit.get(area, 0):
            return "unverified_or_repeated"
        self.last_visit[area] = visit
        count, prior = self.pending.get(area, (0, tokens))
        stable = prior & tokens
        if not corroborated(stable) or self._rivals(tokens, area):
            self.pending.pop(area, None)
            return "training_conflict"
        if kind == "validate":
            self.pending.pop(area, None)
            if count != 2 or stable != prior:
                return "validation_failed"
            self.learned[area] = self.received, stable
            return "promoted"
        if count == 2:
            return "validation_required"
        self.pending[area] = count + 1, stable
        return "staged"

    def _radio(self, tokens, event):
        matches = set()
        observed = set()
        for area, records in self.places.items():
            for ref in records:
                overlap = ref & tokens
                if overlap:
                    observed.add(area)
                if corroborated(overlap):
                    matches.add(area)
        for area, (promoted, ref) in self.learned.items():
            if event["measured_ms"] <= promoted:
                continue
            if ref & tokens:
                observed.add(area)
            if ref <= tokens:
                matches.add(area)
        if len(observed) > 1:
            event.update(type="conflict")
            return "conflicting_places"
        if not matches:
            return "insufficient_evidence"
        area = matches.pop()
        refs = self.places[area]
        anchor = self.anchors.get(area)
        if anchor and len(refs) >= 2 and corroborated(tokens.intersection(*refs)):
            event.update(type="fix", source="radio", **anchor)
            return "reviewed_anchor"
        event.update(type="candidate", source="radio", area_id=area)
        return "area_only"

    def push(self, row):
        """Return (schema-2 replay input, separate local diagnostic)."""
        base = "type measured_ms received_ms"
        extra = {
            "scan": "signals",
            "network": "rtt_ms vpn roaming",
            "height": "area_id verified msl_m error_m",
            "train": "area_id verified visit_id signals",
            "validate": "area_id verified visit_id signals",
            "forget": "area_id",
        }
        check(type(row) is dict and type(row.get("type")) is str)
        kind = row["type"]
        check(kind in extra or kind in CONTROLS)
        fields(row, base + " " + extra.get(kind, ""))
        m = integer(row["measured_ms"])
        r = integer(row["received_ms"], self.received)
        if "area_id" in row:
            area = integer(row["area_id"], 1, U32)
            check(area in self.places)
        if "signals" in row:
            tokens = signature(row["signals"])
        if "verified" in row:
            verified = flag(row["verified"])
        if "visit_id" in row:
            visit = integer(row["visit_id"], 1)
        if kind == "height":
            z = number(row["msl_m"], -12000, 12000)
            error = number(row["error_m"], 0.001, 10000)
        if kind == "network":
            profile = rtts(row["rtt_ms"])
            vpn, roaming = flag(row["vpn"]), flag(row["roaming"])
        if kind in CONTROLS:
            check(m == r)
        self.received = r
        event = dict(schema=2, type="tick", measured_ms=m, received_ms=r)
        report = {"evidence": kind}
        if kind in CONTROLS:
            if kind == "training_grant":
                if not self.consent:
                    self.consent = True
                    self.training_boundary = r
            elif kind in {"training_revoke", "reset", "forget"}:
                if kind == "forget":
                    for mapping in (self.learned, self.pending, self.last_visit):
                        mapping.pop(area, None)
                else:
                    self._clear_training()
                self.boundary = r
                event.update(type="reset")
            report["reason"] = kind
            return event, report

        channel = "training" if kind in {"train", "validate"} else kind
        if channel == "training" and (not self.consent or m <= self.training_boundary):
            report["reason"] = "no_training_consent"
            return event, report
        if not 0 <= r - m <= 5000 or m <= max(self.boundary, self.last.get(channel, -1)):
            report["reason"] = "time_rejected"
            return event, report
        self.last[channel] = m
        if kind == "scan":
            report["reason"] = self._radio(tokens, event)
        elif kind == "network":
            report.update(route_hint(self.routes, profile, vpn, roaming))
        elif kind == "height":
            report.update(vertical_hint(self.heights.get(area), z, error, verified))
        else:
            report["reason"] = self._learn(kind, area, visit, tokens, verified)
        return event, report


def unique(pairs):
    obj = dict(pairs)
    check(len(obj) == len(pairs))
    return obj


def parse(raw):
    return json.loads(raw.decode("utf-8"), object_pairs_hook=unique)


def run(catalog, stream, output, report=None):
    line = 0
    try:
        raw = catalog.read(1048577)
        check(len(raw) <= 1048576)
        site = Site(parse(raw.removeprefix(codecs.BOM_UTF8)))
        while True:
            raw = stream.readline(65536 + len(codecs.BOM_UTF8) + 3)
            if not raw:
                return 0
            line += 1
            if line == 1:
                raw = raw.removeprefix(codecs.BOM_UTF8)
            check(len(raw.removesuffix(b"\n").removesuffix(b"\r")) <= 65536)
            event, diagnostic = site.push(parse(raw))
            print(json.dumps(event, allow_nan=False), file=output)
            if report:
                print(json.dumps(dict(line=line, **diagnostic)), file=report)
    except (ValueError, RecursionError, OverflowError):
        where = f"line {line}" if line else "catalog"
        print(f"Invalid site input at {where}", file=sys.stderr)
        return 1


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("catalog")
    parser.add_argument("--report", action="store_true", help="Write local diagnostics to stderr")
    args = parser.parse_args()
    try:
        with open(args.catalog, "rb") as catalog:
            return run(catalog, sys.stdin.buffer, sys.stdout, sys.stderr if args.report else None)
    except OSError:
        print("Site I/O error", file=sys.stderr)
        return 1


if __name__ == "__main__":
    sys.exit(main())
