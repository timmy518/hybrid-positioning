# Swift and C# examples for the v2 C API

Both executables replay four synthetic observations through the same native
library. They run without sensor access, permission requests or stored data.
The examples check the result, source isolation, missing values, revocation,
grant and handle lifetime. A failed check exits unsuccessfully.

| Time (ms) | Input | Source |
| --- | --- | --- |
| 1000 | WGS84 37°, 127°, horizontal error 3 m, altitude 50 m MSL | Verified synthetic reference |
| 1000 | 100000 Pa | Barometer |
| 2000 | East 3 m, north 4 m, incremental error 0.5 m | Inertial |
| 2000 | 99964 Pa | Barometer |

The expected local displacement is **3 m east, 4 m north and about 3.036865 m
up**. The synchronized altitude is about **53.036865 m above mean sea level**
(MSL). The checks allow 0.000001 m of numerical difference for the two
heights. This is a replay tolerance, with no claim about sensor accuracy.

## Build the native library

Run from the repository root with Rust 1.85 or newer. Use the same 64-bit
architecture for the library and the host process. These commands assume the
default Cargo target directory. When using a custom target directory, replace
`target/release` with its release directory.

```sh
cargo build --locked --release -p hp-ffi
```

## Swift on macOS

Use the Swift compiler from Xcode or Command Line Tools with the macOS SDK.
[Bridge.h](../adapters/apple/Bridge.h) imports the
[shared header](../include/hybrid_positioning.h) and exposes selected macros
as typed constants. Swift uses the imported C layouts directly.

```sh
mkdir -p target/bindings
swiftc -import-objc-header adapters/apple/Bridge.h adapters/apple/*.swift \
  -Ltarget/release -lhp_ffi -Xlinker -rpath -Xlinker "$PWD/target/release" \
  -o target/bindings/swift-smoke
./target/bindings/swift-smoke
```

[Positioning.swift](../adapters/apple/Positioning.swift) wraps the handle.
[AppleInput.swift](../adapters/apple/AppleInput.swift) only converts values.
The [test executable](../adapters/apple/main.swift) constructs synthetic
`CLLocation` values in memory. It never creates a location manager.

* Pass [Core Motion pressure](https://developer.apple.com/documentation/coremotion/cmaltitudedata)
  in kPa to `AppleInput.pressure`. It multiplies by 1000 to obtain Pa. Omit
  the event when the reading is unavailable.
* If the host opts into comparisons, send `AppleInput.comparison` results
  only to a separate `Positioning(mode: hpSystemMode)` instance. These fixes
  always have the system source. Invalid horizontal measurements and readings
  [flagged as software simulations](https://developer.apple.com/documentation/corelocation/cllocationsourceinformation/issimulatedbysoftware)
  are dropped. Older systems may lack this flag. The host manages expiration
  of previous readings and clears the comparison on a change of source.
  The mapper accepts finite [MSL altitude](https://developer.apple.com/documentation/corelocation/cllocation/altitude)
  only with finite, positive vertical accuracy. A valid altitude of 0 m
  survives. A missing altitude leaves both presence flags clear.
* Provide both times in monotonic milliseconds from the same device epoch.
  Convert timestamps in the host before mapping. Do not mix Core Location
  wall time and Core Motion uptime. Omit a reading if its time is uncertain.

The macOS build tests the adapter on the host. An iOS application needs its
own native build for the target architecture and platform, consent handling
and sensor lifecycle.

## Build the iOS XCFramework

On a Mac with full Xcode selected, install the
[Rust iOS targets](https://doc.rust-lang.org/rustc/platform-support/apple-ios.html)
and use the same checkout for all components.

```sh
rustup target add aarch64-apple-ios aarch64-apple-ios-sim x86_64-apple-ios
python3 tools/build_apple.py
```

[The build script](../tools/build_apple.py) creates
`target/apple/HybridPositioning.xcframework`. It packages separate device
and simulator static archives with the public C header and a Swift module
map. The iOS and iPadOS deployment target is 15. The device slice is ARM64.
The simulator slice supports ARM64 and x86_64. The script checks the
[XCFramework](https://developer.apple.com/documentation/xcode/creating-a-multiplatform-binary-framework-bundle)
metadata and links the Swift example against every packaged architecture.
These are compile and link checks. The native macOS example above runs the
calculations. No provisioning profile, signing identity or device is used.

Add the XCFramework to **Frameworks, Libraries, and Embedded Content** in the
host's Xcode target and select **Do Not Embed** for this static library.
Add [Positioning.swift](../adapters/apple/Positioning.swift) and optionally
[AppleInput.swift](../adapters/apple/AppleInput.swift) to that target.
The Swift wrappers import `hp_ffi` from the framework. Do not add the
command-line `main.swift` to the app. Within the host target, use
`let engine = try Positioning()`, `try engine.push(observation)` and
`try decision.xyz()`. Close the engine when its session ends.

## C# on Windows (x64)

In PowerShell, use the .NET Framework compiler that ships with the 64-bit
Windows .NET Framework 4.x installation. Place the DLL beside the executable.

```powershell
New-Item -ItemType Directory -Force target/bindings | Out-Null
& "$env:WINDIR\Microsoft.NET\Framework64\v4.0.30319\csc.exe" /nologo /warnaserror+ /platform:x64 /out:target\bindings\Smoke.exe adapters\dotnet\*.cs
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
Copy-Item target/release/hp_ffi.dll target/bindings/ -Force
& .\target\bindings\Smoke.exe
```

## C# with the .NET 8 SDK

On Linux, build the [console project](../adapters/dotnet/Smoke.csproj) and
place the native library beside the managed assembly.

```sh
dotnet build adapters/dotnet/Smoke.csproj -c Release \
  --artifacts-path target/bindings/dotnet -o target/bindings/managed
cp target/release/libhp_ffi.so target/bindings/managed/
dotnet target/bindings/managed/Smoke.dll
```

The same project works with the corresponding native library filename on
Windows (`hp_ffi.dll`) or macOS (`libhp_ffi.dylib`).
[Positioning.cs](../adapters/dotnet/Positioning.cs) uses Cdecl P/Invoke,
sequential layout with default packing and 32-bit integer flags.
[Smoke.cs](../adapters/dotnet/Smoke.cs) demonstrates the subset of tags used
here. No third-party packages are required.

## Calling conventions and state

* The [C API](c-api.md) is additive. The base `hp_abi_version()` remains 1.
  The examples check structure sizes and call the v2 exports, starting with
  `hp_v2_default_config`. Use the library and header from the same checkout.
* Send samples in receipt order. Use a separate instance for every device,
  clock epoch and mode. Both wrappers serialize native calls, including
  destruction. Use `defer` with `close()` in Swift or `using` in C#. Neither
  wrapper accepts pushes after closing. A native internal error closes the
  handle. The host must discard cached inputs when permission is withdrawn.
* A failed call throws. A successful call may still report an excluded or
  invalid observation. Inspect the decision's state, reason and timestamps.
  Read each raw value only when its presence flag is 1. The example
  properties expose missing values as `nil` or `null`. Local east and north
  use `has_local`. Up and MSL altitude have separate vertical flags.
  `positionAltitude` in Swift and `PositionAltitude` in C# read the
  synchronized position's MSL field.
* Use `try decision.xyz()` in Swift or `decision.Xyz` in C# for a combined
  local coordinate. Both call `hp_v2_get_xyz`. A new horizontal origin
  can leave a recent vertical reading visible while the combined point
  is absent. Both examples test that case.
