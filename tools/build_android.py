"""Build the two native libraries and the foreground sample. Never select or install on a device."""
import argparse
import os
from pathlib import Path
import shutil
import subprocess
import sys
import zipfile

ROOT = Path(__file__).resolve().parents[1]
NDK = "28.2.13676358"
TARGETS = {"arm64-v8a": "aarch64-linux-android", "x86_64": "x86_64-linux-android"}
HOSTS = {"linux": "linux-x86_64", "win32": "windows-x86_64", "darwin": "darwin-x86_64"}


def execute(args, env, capture=False):
    result = subprocess.run(args, cwd=ROOT, env=env, check=True,
                            stdout=subprocess.PIPE if capture else None, text=True)
    return result.stdout


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--offline", action="store_true", help="use only cached build dependencies")
    parser.add_argument("--device-tests", action="store_true", help="also assemble the test APK without installing it")
    parser.add_argument("--native-only", action="store_true", help="skip Gradle and APK verification")
    args = parser.parse_args()
    if not os.environ.get("ANDROID_HOME"):
        parser.error("set ANDROID_HOME to the SDK directory")
    sdk = Path(os.environ["ANDROID_HOME"]).resolve()
    ndk = Path(os.environ.get("ANDROID_NDK_HOME", sdk / "ndk" / NDK)).resolve()
    if sys.platform not in HOSTS:
        parser.error("unsupported NDK host")
    tools = ndk / "toolchains/llvm/prebuilt" / HOSTS[sys.platform] / "bin"
    suffix = ".exe" if sys.platform == "win32" else ""
    clang = tools / ("clang" + suffix)
    if not clang.is_file() or NDK not in (ndk / "source.properties").read_text(encoding="utf-8"):
        parser.error("expected Android NDK " + NDK + " under ANDROID_HOME or ANDROID_NDK_HOME")
    env = dict(os.environ, ANDROID_HOME=str(sdk), ANDROID_NDK_HOME=str(ndk))
    offline = ["--offline"] if args.offline else []
    target = ROOT / "target/android-adapter/rust"
    # Do not let a host-target flag accidentally replace Android linker settings.
    env.pop("CARGO_ENCODED_RUSTFLAGS", None)
    for abi, triple in TARGETS.items():
        opts = [f"--target={triple}26", "-Wl,-soname,libhp_ffi.so", "-Wl,-z,max-page-size=16384"]
        env["RUSTFLAGS"] = " ".join("-C link-arg=" + opt for opt in opts)
        env["CARGO_TARGET_" + triple.upper().replace("-", "_") + "_LINKER"] = str(clang)
        execute(["cargo", "build", "--locked", *offline, "--release", "--target", triple,
                 "--target-dir", target, "-p", "hp-ffi"], env)
        lib = target / triple / "release/libhp_ffi.so"
        dest = ROOT / "target/android-libs" / abi
        dest.mkdir(exist_ok=True, parents=True)
        shutil.copy2(lib, dest)
        print(abi, "native library before APK stripping", lib.stat().st_size, "bytes")
    if args.native_only:
        return
    gradle = shutil.which("gradle.bat" if suffix else "gradle")
    if not gradle:
        parser.error("add Gradle 8.11.1 to PATH")
    tests = ["assembleDebugAndroidTest"] if args.device_tests else []
    execute([gradle, "--no-daemon", "--max-workers=4", *offline, "-p", "adapters/android",
             "testDebugUnitTest", "lintDebug", "assembleDebug", *tests], env)
    apk = ROOT / "target/android-adapter/build/outputs/apk/debug/hybrid-sample-debug.apk"
    build_tools = sdk / "build-tools/35.0.0"
    permissions = execute([build_tools / ("aapt" + suffix), "dump", "permissions", apk], env, True)
    allowed = {"android.permission." + p for p in
               ("ACCESS_COARSE_LOCATION", "ACCESS_FINE_LOCATION", "ACTIVITY_RECOGNITION")}
    names = {line.split("'")[1] for line in permissions.splitlines() if line.startswith("uses-permission")}
    if names != allowed:
        raise SystemExit("unexpected app permissions")
    execute([build_tools / ("zipalign" + suffix), "-c", "-P", "16", "4", apk], env)
    with zipfile.ZipFile(apk) as archive:
        native = {n for n in archive.namelist() if n.endswith(".so")}
        if native != {f"lib/{abi}/lib{lib}.so" for abi in TARGETS for lib in ("hp_ffi", "hp_android")}:
            raise SystemExit("missing or unexpected native library")
        for entry in sorted(native):
            print(entry, len(archive.read(entry)), "bytes")
    print("Verified", apk)


if __name__ == "__main__":
    main()
