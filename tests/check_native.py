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
    """Read the three flat, fixed-width v1 structs from the checked-in header."""
    match = re.search(r"typedef struct hp_" + name + r" \{([^}]+)\}", HEADER)
    types = {"uint32_t": c.c_uint32, "uint64_t": c.c_uint64, "double": c.c_double}
    fields = re.findall(r"^\s*(\w+) (\w+);", match.group(1), re.MULTILINE)
    struct = type(name, (c.Structure,), {"_fields_": [(k, types[t]) for t, k in fields]})
    if c.sizeof(struct) != TAGS[name.upper() + "_SIZE"]:
        raise ValueError(f"Incompatible {name} layout")
    return struct


Config, Event, Decision = map(layout, ("config", "event", "decision"))


def library(path):
    name = {"win32": "hp_ffi.dll", "darwin": "libhp_ffi.dylib"}.get(sys.platform, "libhp_ffi.so")
    lib = c.CDLL(str(path / name))
    lib.hp_abi_version.argtypes = []
    lib.hp_v1_create.argtypes = [c.POINTER(Config), c.POINTER(c.c_void_p)]
    lib.hp_v1_push.argtypes = [c.c_void_p, c.POINTER(Event), c.POINTER(Decision)]
    lib.hp_v1_destroy.argtypes = [c.c_void_p]
    for fn in (lib.hp_abi_version, lib.hp_v1_create, lib.hp_v1_push, lib.hp_v1_destroy):
        fn.restype = c.c_uint32
    if lib.hp_abi_version() != TAGS["ABI_VERSION"]:
        raise ValueError("Incompatible ABI version")
    return lib


def expected(row):
    p, d, h = (row[k] or {} for k in ("position", "relative", "relative_height"))
    return Decision(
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


def check(status):
    if status != TAGS["OK"]:
        raise RuntimeError(f"C API returned {status}")


def compare(lib, cli, recording, age, gap, error):
    path = ROOT / "examples/replay" / (recording + ".jsonl")
    events = path.read_text(encoding="utf-8").splitlines()
    args = [str(cli), "--max-age-ms", str(age), "--max-gap-ms", str(gap),
            "--max-error-m", str(error), str(path)]
    decisions = subprocess.check_output(args).splitlines()
    if len(events) != len(decisions) or not events:
        raise AssertionError(f"Unexpected output length for {recording}")
    handle = c.c_void_p()
    decision = Decision()
    check(lib.hp_v1_create(c.byref(Config(age, gap, error)), c.byref(handle)))
    try:
        for number, (raw, line) in enumerate(zip(events, decisions), 1):
            data = json.loads(raw)
            kind = TAGS[data.pop("type").upper()]
            if data.get("msl_m") is None:
                data.pop("msl_m", None)
            event = Event(kind=kind, has_msl="msl_m" in data, **data)
            check(lib.hp_v1_push(handle, c.byref(event), c.byref(decision)))
            reference = expected(json.loads(line))
            for key, typ in Decision._fields_:
                a, b = getattr(reference, key), getattr(decision, key)
                if typ == c.c_double and math.isclose(a, b, rel_tol=1e-12, abs_tol=1e-12):
                    continue
                if a != b:
                    raise AssertionError(f"{recording} line {number}, {key} differs")
    finally:
        check(lib.hp_v1_destroy(handle))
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
    count = sum(compare(lib, cli, *case) for case in cases)
    print(f"CLI and C library agree on {count} decisions across {len(cases)} scenarios")


if __name__ == "__main__":
    main()
