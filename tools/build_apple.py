"""Build an iOS XCFramework and link Swift against each packaged slice on macOS."""
import os
from pathlib import Path
import plistlib
import shutil
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "target/apple"
APPLE = ROOT / "adapters/apple"
MIN_IOS = "15.0"
PLATFORMS = (
    ("iphoneos", "arm64", "aarch64-apple-ios"),
    ("iphonesimulator", "arm64", "aarch64-apple-ios-sim"),
    ("iphonesimulator", "x86_64", "x86_64-apple-ios"),
)


def run(*command, env=None, capture=False):
    result = subprocess.run(command, cwd=ROOT, check=True, env=env, text=True,
                            stdout=subprocess.PIPE if capture else None)
    return result.stdout.strip() if capture else None


def build_libraries(folder):
    rust = OUT / "rust"
    built = []
    for sdk, _, target in PLATFORMS:
        sdk_path = run("xcrun", "--sdk", sdk, "--show-sdk-path", capture=True)
        env = dict(os.environ, SDKROOT=sdk_path, IPHONEOS_DEPLOYMENT_TARGET=MIN_IOS)
        run("cargo", "rustc", "--locked", "--release", "-p", "hp-ffi",
            "--target", target, "--target-dir", rust, "--crate-type", "staticlib", env=env)
        built.append(rust / target / "release/libhp_ffi.a")
    device, arm, intel = built
    simulator = folder / "libhp_ffi.a"
    # Only combine architectures of the same destination.
    run("xcrun", "lipo", "-create", arm, intel, "-output", simulator)
    return device, simulator


def package(folder, device, simulator):
    headers = folder / "Headers"
    headers.mkdir()
    shutil.copy2(ROOT / "include/hybrid_positioning.h", headers)
    bridge = (APPLE / "Bridge.h").read_text(encoding="utf-8")
    bridge = bridge.replace("../../include/hybrid_positioning.h", "hybrid_positioning.h")
    (headers / "Bridge.h").write_text(bridge, encoding="utf-8")
    (headers / "module.modulemap").write_text(
        'module hp_ffi {\n  header "Bridge.h"\n  export *\n}\n', encoding="utf-8")
    bundle = folder / "HybridPositioning.xcframework"
    run("xcodebuild", "-create-xcframework", "-library", device, "-headers", headers,
        "-library", simulator, "-headers", headers, "-output", bundle)
    return bundle


def check_bundle(bundle, folder):
    info = plistlib.loads((bundle / "Info.plist").read_bytes())
    entries = info["AvailableLibraries"]
    seen = set()
    for entry in entries:
        if entry["SupportedPlatform"] != "ios":
            raise SystemExit("unexpected XCFramework platform")
        variant = entry.get("SupportedPlatformVariant", "")
        if variant not in ("", "simulator"):
            raise SystemExit("unexpected XCFramework variant")
        sdk = "iphonesimulator" if variant else "iphoneos"
        base = bundle / entry["LibraryIdentifier"]
        library, headers = base / entry["LibraryPath"], base / entry["HeadersPath"]
        sdk_path = run("xcrun", "--sdk", sdk, "--show-sdk-path", capture=True)
        actual = set(run("xcrun", "lipo", "-archs", library, capture=True).split())
        if actual != set(entry["SupportedArchitectures"]):
            raise SystemExit("packaged architectures differ from Info.plist")
        for arch in sorted(actual):
            target = f"{arch}-apple-ios{MIN_IOS}" + ("-simulator" if variant else "")
            # A link test only. Never install, run, sign or ship this test executable.
            run("xcrun", "--sdk", sdk, "swiftc", "-sdk", sdk_path, "-target", target,
                "-I", headers, *sorted(APPLE.glob("*.swift")), library,
                "-framework", "Security", "-liconv", "-o", folder / target)
            print("Linked Swift against", target)
            seen.add((sdk, arch))
    if len(entries) != 2 or seen != {(sdk, arch) for sdk, arch, _ in PLATFORMS}:
        raise SystemExit("unexpected device or simulator slices")


def main():
    if sys.platform != "darwin":
        raise SystemExit("use a Mac with Xcode and the iOS SDKs")
    OUT.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=OUT) as work:
        folder = Path(work)
        bundle = package(folder, *build_libraries(folder))
        check_bundle(bundle, folder)
        destination = OUT / bundle.name
        if destination.exists():
            # Replace only an existing build with the same generated layout.
            def layout(path):
                return {p.relative_to(path) for p in path.rglob("*")}
            if (destination.is_symlink() or any(p.is_symlink() for p in destination.rglob("*"))
                    or layout(destination) != layout(bundle)):
                raise SystemExit("existing XCFramework contents differ, use a clean target/apple")
        shutil.copytree(bundle, destination, dirs_exist_ok=True)
        print("Verified", destination)


if __name__ == "__main__":
    main()
