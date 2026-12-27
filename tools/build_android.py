"""Package the Kotlin AAR and build its foreground consumer. Never select or install on a device."""
import argparse
import io
import os
from pathlib import Path
import shutil
import subprocess
import sys
import xml.etree.ElementTree as ET
import zipfile

ROOT = Path(__file__).resolve().parents[1]
NDK = "28.2.13676358"
TARGETS = {"arm64-v8a": "aarch64-linux-android", "x86_64": "x86_64-linux-android"}
HOSTS = {"linux": "linux-x86_64", "win32": "windows-x86_64", "darwin": "darwin-x86_64"}


def execute(args, env, capture=False):
    result = subprocess.run(args, cwd=ROOT, env=env, check=True,
                            stdout=subprocess.PIPE if capture else None, text=True)
    return result.stdout


def verify_aar(aar):
    with zipfile.ZipFile(aar) as archive:
        manifest = ET.fromstring(archive.read("AndroidManifest.xml"))
        if any(child.tag != "uses-sdk" for child in manifest):
            raise SystemExit("engine AAR declares permissions, features or app components")
        path = "io/github/timmy518/hybridpositioning/"
        with zipfile.ZipFile(io.BytesIO(archive.read("classes.jar"))) as jar:
            classes = {name for name in jar.namelist() if name.endswith(".class")}
            required = {path + name + ".class" for name in ("Engine", "Event", "Kind", "Snapshot", "Stride")}
            if not required <= classes or any(not name.startswith(path) for name in classes):
                raise SystemExit("wrong classes in engine AAR")
        if b"io.github.timmy518.hybridpositioning.Engine" not in archive.read("proguard.txt"):
            raise SystemExit("missing JNI name preservation")
        libraries = {f"jni/{abi}/libhp_{lib}.so" for abi in TARGETS for lib in ("android", "ffi")}
        if libraries != {n for n in archive.namelist() if n.endswith(".so")}:
            raise SystemExit("wrong native contents in engine AAR")
        print("Verified", aar, aar.stat().st_size, "bytes")
        return {name.replace("jni/", "lib/"): archive.read(name) for name in libraries}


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
    command = [gradle, "--no-daemon", "--max-workers=4", *offline, "-p", "adapters/android"]
    execute([*command, ":engine:assembleRelease", ":engine:lintRelease"], env)
    aar = ROOT / "target/android-adapter/engine/outputs/aar/engine-release.aar"
    libraries = verify_aar(aar)
    # Consume the actual archive to catch incomplete JNI packaging or invisible APIs.
    tests = [":assembleDebugAndroidTest"] if args.device_tests else []
    execute([*command, "-PusePackedEngine", ":testDebugUnitTest", ":lintDebug",
             ":assembleDebug", *tests], env)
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
            if archive.read(entry) != libraries[entry]:
                raise SystemExit("app and AAR libraries differ")
            print(entry, len(libraries[entry]), "bytes")
    print("Verified", apk)


if __name__ == "__main__":
    main()
