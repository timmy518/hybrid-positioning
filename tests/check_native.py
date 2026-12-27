"""Cross-check the installed C ABI against the Rust CLI on synthetic inputs only."""
import ctypes as c
import json
import math
from pathlib import Path
import re
import subprocess
import sys


ROOT = Path(__file__).resolve().parents[1]
HEADER = (ROOT / "include/hybrid_positioning.h").read_text(encoding="utf-8")
TAGS = {key: int(value) for key, value in re.findall(
    r"^#define HP_(\w+)\s+UINT32_C\((\d+)\)", HEADER, re.MULTILINE
)}


def layout(name):
    """Read a flat, fixed-width struct from the checked-in header."""
    match = re.search(r"typedef struct hp_" + name + r" \{([^}]+)\}", HEADER)
    types = {"uint32_t": c.c_uint32, "uint64_t": c.c_uint64, "double": c.c_double}
    fields = re.findall(r"^\s*(\w+) (\w+);", match.group(1), re.MULTILINE)
    struct = type(name, (c.Structure,), {"_fields_": [(k, types[t]) for t, k in fields]})
    if c.sizeof(struct) != TAGS[name.upper() + "_SIZE"]:
        raise ValueError(f"Incompatible {name} layout")
    return struct


Config, Event, Decision = map(layout, ("config", "event", "decision"))
ConfigV2, EventV2, DecisionV2 = map(layout, ("v2_config", "v2_event", "v2_decision"))
Xyz = layout("v2_xyz")


def library(path):
    name = {"win32": "hp_ffi.dll", "darwin": "libhp_ffi.dylib"}.get(sys.platform, "libhp_ffi.so")
    lib = c.CDLL(str(path / name))
    lib.hp_abi_version.argtypes = []
    lib.hp_v1_create.argtypes = [c.POINTER(Config), c.POINTER(c.c_void_p)]
    lib.hp_v1_push.argtypes = [c.c_void_p, c.POINTER(Event), c.POINTER(Decision)]
    lib.hp_v1_destroy.argtypes = [c.c_void_p]
    lib.hp_v2_default_config.argtypes = [c.POINTER(ConfigV2)]
    lib.hp_v2_create.argtypes = [c.POINTER(ConfigV2), c.POINTER(c.c_void_p)]
    lib.hp_v2_create_guarded.argtypes = [c.POINTER(ConfigV2), c.c_double, c.c_uint64, c.POINTER(c.c_void_p)]
    lib.hp_v2_travel_event.argtypes = [c.c_uint64, c.c_uint64, c.c_double, c.c_double,
                                        c.c_double, c.c_double, c.POINTER(EventV2)]
    lib.hp_v2_push.argtypes = [c.c_void_p, c.POINTER(EventV2), c.POINTER(DecisionV2)]
    lib.hp_v2_get_xyz.argtypes = [c.POINTER(DecisionV2), c.POINTER(Xyz)]
    lib.hp_v2_destroy.argtypes = [c.c_void_p]
    for fn in (lib.hp_abi_version, lib.hp_v1_create, lib.hp_v1_push, lib.hp_v1_destroy,
               lib.hp_v2_default_config, lib.hp_v2_create, lib.hp_v2_push,
               lib.hp_v2_get_xyz, lib.hp_v2_travel_event, lib.hp_v2_create_guarded, lib.hp_v2_destroy):
        fn.restype = c.c_uint32
    if lib.hp_abi_version() != 1 or TAGS["ABI_VERSION"] != 1:
        raise ValueError("Incompatible ABI version")
    return lib


def expected(row, v2):
    p, d, h = (row[k] or {} for k in ("position", "relative", "relative_height"))
    values = dict(
        state=TAGS["STATE_" + row["state"].upper()],
        reason=TAGS["REASON_" + row["reason"].upper()],
        has_position=bool(p), has_msl=p.get("msl_m") is not None,
        has_relative=bool(d), has_relative_height=bool(h),
        measured_ms=p.get("measured_ms", 0), fix_ms=p.get("fix_ms", 0),
        relative_ms=d.get("measured_ms", 0), relative_height_ms=h.get("measured_ms", 0),
        pressure_reference_ms=h.get("reference_ms", 0),
        latitude_deg=p.get("latitude_deg", 0), longitude_deg=p.get("longitude_deg", 0),
        horizontal_error_m=p.get("horizontal_error_m", 0), msl_m=p.get("msl_m") or 0,
        east_m=d.get("east_m", 0), north_m=d.get("north_m", 0), error_m=d.get("error_m", 0),
        relative_height_m=h.get("change_m", 0),
    )
    if not v2:
        return Decision(**values)
    if row["schema"] != 2 or not isinstance(row["synchronized"], bool):
        raise AssertionError("Expected a schema 2 decision with a boolean synchronized field")
    local, z = row["local"], row["vertical"]
    values.update(
        mode=TAGS["MODE_" + row["mode"].upper()],
        has_source=row["source"] is not None,
        source=TAGS["SOURCE_" + row["source"].upper()] if row["source"] is not None else 0,
        has_area_id=row["area_id"] is not None,
        area_id=row["area_id"] or 0,
        synchronized=row["synchronized"],
        has_local=local is not None,
        vertical_state=TAGS["STATE_" + z["state"].upper()],
        vertical_reason=TAGS["REASON_" + z["reason"].upper()],
    )
    if local is not None:
        for key in ("east_m", "north_m", "error_m", "measured_ms", "reference_ms"):
            values["local_" + key] = local[key]
    for key in ("msl_m", "up_m", "error_m", "measured_ms", "reference_ms", "source"):
        value = z[key]
        values["has_vertical_" + key.removesuffix("_m")] = value is not None
        if value is not None:
            values["vertical_" + key] = TAGS["SOURCE_" + value.upper()] if key == "source" else value
    return DecisionV2(**values)


def decode(lib, raw, v2):
    data = json.loads(raw)
    if v2 and data["type"] in ("steps", "travel"):
        event = EventV2()
        steps = data["type"] == "steps"
        distance = data["count"] * data["step_m"] if steps else data["distance_m"]
        bound = data["count"] * data["step_error_m"] if steps else data["distance_error_m"]
        check(lib.hp_v2_travel_event(data["measured_ms"], data["received_ms"], distance,
                                     data["heading_deg"], bound, data["heading_error_deg"],
                                     c.byref(event)))
        return event
    kind = TAGS[data.pop("type").upper()]
    if data.get("msl_m") is None:
        data.pop("msl_m", None)
    data["has_msl"] = "msl_m" in data
    if v2:
        data.pop("schema", None)
        data["source"] = TAGS["SOURCE_" + data.get("source", "verified").upper()]
        for key, flag in (("vertical_error_m", "has_vertical_error"),
                          ("pressure_error_pa", "has_pressure_error")):
            if data.get(key) is None:
                data.pop(key, None)
            data[flag] = key in data
    event_type = EventV2 if v2 else Event
    unknown = set(data).difference(dict(event_type._fields_))
    if unknown:
        raise ValueError(f"Unmapped input fields: {unknown}")
    return event_type(kind=kind, **data)


def check(status):
    if status != TAGS["OK"]:
        raise RuntimeError(f"C API returned {status}")


def check_fields(where, reference, actual):
    for key, typ in actual._fields_:
        a, b = getattr(reference, key), getattr(actual, key)
        if typ == c.c_double and math.isclose(a, b, rel_tol=1e-12, abs_tol=1e-12):
            continue
        if a != b:
            raise AssertionError(f"{where}, {key}: CLI {a}, C {b}")


def compare(lib, cli, recording, limits=None, mode=None, speed=None):
    v2 = mode is not None
    path = ROOT / "examples/replay" / (recording + ".jsonl")
    events = path.read_text(encoding="utf-8").splitlines()
    args = [str(cli)]
    if v2:
        create, push, destroy = lib.hp_v2_create, lib.hp_v2_push, lib.hp_v2_destroy
        config, decision, xyz = ConfigV2(), DecisionV2(), Xyz()
        check(lib.hp_v2_default_config(c.byref(config)))
        if mode != "independent":
            args.extend(["--mode", mode])
            config.mode = TAGS["MODE_" + mode.upper()]
    else:
        create, push, destroy = lib.hp_v1_create, lib.hp_v1_push, lib.hp_v1_destroy
        config, decision = Config(), Decision()
    if limits:
        age, gap, error = limits
        config.max_age_ms, config.max_gap_ms, config.max_error_m = limits
        args.extend(["--max-age-ms", str(age), "--max-gap-ms", str(gap),
                     "--max-error-m", str(error)])
    if speed is not None:
        args.extend(["--confirm-speed-mps", str(speed)])
    decisions = subprocess.check_output([*args, str(path)]).splitlines()
    if len(events) != len(decisions) or not events:
        raise AssertionError(f"Unexpected output length for {recording}")
    handle = c.c_void_p()
    if speed is not None:
        check(lib.hp_v2_create_guarded(c.byref(config), speed, 5000, c.byref(handle)))
    else:
        check(create(c.byref(config), c.byref(handle)))
    try:
        for number, (raw, line) in enumerate(zip(events, decisions), 1):
            event = decode(lib, raw, v2)
            check(push(handle, c.byref(event), c.byref(decision)))
            row = json.loads(line)
            where = f"{recording} ({mode or 'v1'}) line {number}"
            check_fields(where, expected(row, v2), decision)
            if v2:
                check(lib.hp_v2_get_xyz(c.byref(decision), c.byref(xyz)))
                point = row["xyz"]
                check_fields(where, Xyz(has_xyz=point is not None, **(point or {})), xyz)
    finally:
        check(destroy(handle))
    return len(events)


def main():
    path = Path(sys.argv[1]).resolve() if len(sys.argv) == 2 else ROOT / "target/release"
    lib = library(path)
    cli = path / ("hp-replay.exe" if sys.platform == "win32" else "hp-replay")
    cases = [
        ("tunnel", 5000, 30000, 50),
        ("tunnel", 5000, 2000, 50),
        ("parking", 15000, 30000, 4.5),
        ("arrival", 5000, 30000, 50),
        ("privacy", 5000, 30000, 50),
    ]
    legacy = sum(compare(lib, cli, name, limits) for name, *limits in cases)
    current = sum(compare(lib, cli, name, limits, "independent") for name, *limits in cases)
    current += compare(lib, cli, "xyz", mode="independent")
    current += compare(lib, cli, "indoor", mode="independent")
    current += compare(lib, cli, "controls", mode="independent", speed=4)
    for mode in ("independent", "device_gnss", "system"):
        current += compare(lib, cli, "axes", mode=mode)
    print(f"CLI and C library agree on {legacy} v1 and {current} v2 decisions")


if __name__ == "__main__":
    main()
