# Offline XYZ replay viewer

Open [tools/viewer/index.html](../tools/viewer/index.html) from a local checkout in a recent browser. Keep the CSS and JavaScript files beside it. The page works over `file://` with no server, package installation, build step or external assets.

The initial **Parking ramp** is a synthetic 42-event session. Choose **한국어** or **EN** for the interface. Source names, modes and reason codes keep their CLI spelling.

## Optional single-file version with the Rust engine

The [packager](../tools/package_viewer.py) embeds the local WebAssembly build, scripts, styles and four synthetic observations into one offline HTML file. With Rust, Python 3.9+ and Node.js 22+ installed, run

```sh
rustup target add wasm32-unknown-unknown
cargo build --release --locked --target wasm32-unknown-unknown -p hp-replay --example hp_web
node tests/check_web.js
python tools/package_viewer.py
```

Open `target/hybrid-positioning.html`. No local server is required. Choose **Try XYZ** to run the README observations through the Rust engine and inspect line 4. Select the preceding line to see XY while XYZ is unavailable. **Load demo** restores the larger synthetic ramp.

- **Open input** runs a raw [recording](replay.md) on the embedded engine. Choose the input mode and optional confirmation speed before opening the file. Zero switches off the continuity check. A positive speed enables it with a 5 s interval. Other limits use the engine defaults. Reopen the input to apply changed settings.
- **Open output** and drag and drop read previously computed schema 2 decisions under the policy used to produce them. Raw inputs always require the explicit input button.
- Each input gets a new WebAssembly instance with no imports. The [adapter](../crates/replay/examples/web.rs) passes one bounded record at a time through the same Rust `Stream` as the CLI. Rejected input aborts the file. The viewer keeps the previous successful display until cleared. The page embeds its own module and never loads programs from selected data files.

## Open a replay

1. Run [hp-replay](replay.md) on a synthetic input. For example, from the repository root in a shell with UTF-8 output, run

   ```sh
   cargo run --locked -p hp-replay -- examples/replay/xyz.jsonl > xyz-output.jsonl
   ```

2. Choose **Open JSONL** or drop the output file anywhere on the page. Use normal schema 2 decisions. Raw event inputs, schema 1 records and `--compare-gap-ms` summaries lack the required fields.
3. Select event 4 in this example. The local readout shows 3 m east and 4 m north. **MSL** shows about 53.04 m above mean sea level. **Relative** shows about 3.04 m of rise. Compare event 3 to see the previous height retained while XY has moved ahead.

Use one device, clock epoch and mode per file. The viewer keeps file order. A format error identifies the one-based file line and leaves the previous replay loaded. **Clear** removes the displayed replay and cancels pending display updates. **Load demo** restores the embedded sample.

## Inspect a decision

- **Time cursor**. Select a row, use the previous and next buttons, or focus the slider and use the arrow keys, Home and End. Playback advances one event every 650 ms, independent of the recorded intervals. Elapsed time is measured from the first receipt. The detail panel gives the input measurement and receipt times in milliseconds.
- **Local path**. East is right and north is up, with equal axis scales in meters. Only the contiguous segment containing the selection appears. The range above the plot gives its first and last line numbers. An absent position leaves this plot blank. Click near a point to select it.
- **Height**. The chart uses `vertical.msl_m` and `vertical.up_m` independently. A missing channel stays blank. Gray bands mark missing decisions, and hollow dots indicate unchanged readings with the same measurement time. The horizontal axis uses receipt time, switching to event order for backward or all-equal times. Click to select the nearest receipt. Ties and coincident path points can overlap. Use the timeline or slider to reach each event.
- **State and reason**. The first reason column reports the event outcome. The Z reason comes from the vertical snapshot. A late or rejected event can leave earlier, still-visible evidence on either axis. Check the measurement time under each axis. Held, unknown, candidate and disabled states supply no point for that axis. A candidate area is an identifier only.
- **Synchronization**. The viewer uses the recorded `synchronized` flag when both axes exist. **Time sync only** means no shared reference timestamp was found. Separate XY and Z readings can be useful even without a joint XYZ result. The XYZ line shows the joined result emitted by the engine. Input rows with a conflicting XYZ tuple fail validation. The synthetic demo shows its corresponding local tuple.
- **Uncertainty**. The circle represents local displacement error, excluding the global anchor error. The vertical bar represents the selected height error. Bounds may extend beyond the plot. Read numeric values in the detail panel. A dash means missing, including unknown error. The viewer assigns no confidence percentage.

Each axis breaks independently at missing values, changed or missing reference times, and backward receipt or axis measurement times. XY also breaks between relative and globally anchored motion. Lines show adjacent decisions, including retained snapshots. Elapsed silence alone cannot reveal an outage. Supply ticks and explicit boundaries during replay to expose expiration and resets.

## Limits and privacy

The viewer reads a whole file in memory, up to 16 MiB and 20,000 nonblank events. Use UTF-8 or UTF-16LE with a byte order mark. The loader checks the fields needed for display. It skips blank lines and ignores unrelated fields. It does not validate every CLI invariant or detect duplicate JSON keys. Meter values outside ±10¹² are rejected. Timestamps use integer arithmetic. Browsers without access to original JSON number tokens reject timestamps above the safe integer range to avoid rounding them. Chart geometry and displayed meter values are rounded.

The page uses local scripts and canvas. It makes no network requests and does not save recordings in browser storage, print raw rows or display filenames or geographic coordinates. Timing, local paths, area IDs and heights may still identify a trip. Withdrawal suppresses the current values. Earlier decisions remain inspectable until the file is cleared or replaced. Clearing cannot erase the source file, browser history or underlying memory securely.

## Check the viewer

Run the dependency-free tests from the repository root using a recent Node.js version.

```sh
node --test tools/viewer/viewer.test.js
```

The tests exercise parsing, ordering, synthetic snapshots, origin boundaries, missing values, error handling and chart geometry with a canvas stub. They do not verify browser rendering, file permissions or screen reader behavior.
