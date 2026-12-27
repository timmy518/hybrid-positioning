# Offline site matching

[`site_match.py`](../tools/site/site_match.py) is an optional Python 3.10+ standard library adapter. It reads a local reference catalog and a stream from one device and clock epoch. It does no sensing, network probing, file writes or background work. The host supplies authorized, time-aligned observations and is responsible for checking provenance. All thresholds below are conservative example policy choices without field validation.

## Try the synthetic catalog

Run from the repository root. The coordinates, times, signals and heights are invented. On Windows substitute the installed Python launcher and pipe the five JSON lines to the same command.

```sh
python tools/site/site_match.py tools/site/synthetic.json --report <<'END'
{"type":"scan","measured_ms":100,"received_ms":105,"signals":["cell_ssssssssssss","wifi_tttttttttttt"]}
{"type":"scan","measured_ms":200,"received_ms":205,"signals":["wifi_wwwwwwwwwwww","ble_xxxxxxxxxxxx"]}
{"type":"network","measured_ms":190,"received_ms":206,"rtt_ms":[12,35,40],"vpn":false,"roaming":false}
{"type":"height","measured_ms":200,"received_ms":207,"area_id":7,"verified":true,"msl_m":53.5,"error_m":0.3}
{"type":"scan","measured_ms":300,"received_ms":305,"signals":["wifi_wwwwwwwwwwww","ble_xxxxxxxxxxxx","cell_ssssssssssss"]}
END
python -m unittest discover -s tools/site -v
```

To run the same example in PowerShell, read the JSON lines directly from this guide. The adapter accepts a UTF-8 BOM at the start of the catalog or stream.

```powershell
Get-Content -Encoding UTF8 docs/site.md | Where-Object { $_.StartsWith('{') } | python tools/site/site_match.py tools/site/synthetic.json --report
```

Standard output contains one [replay input](replay.md) per line in receipt order, with `schema: 2` and both input timestamps. Expect a radio candidate for area 8, a radio fix at the supplied anchor, two ticks and a horizontal `conflict` (hold). Pipe stdout alone into `hp-replay -`. A tick can leave an earlier result visible. Only the core decides whether a submitted observation changes state.

With `--report`, stderr gives separate JSON diagnostics with `line`, `evidence` (the input type) and `reason`. The example network row gives route 20 and the height row gives floor 2, 3.5 m above terrain, with a 0.5 m combined bound. Neither hint changes the radio match. Keep stderr separate from replay. On failure the CLI exits nonzero with a plain error message identifying the catalog or input line where available. Earlier output remains. The Python API is `Site(catalog_dict).push(row_dict)`, returning an event and diagnostic without a line number. Discard the session after invalid input (`ValueError`).

## Catalog

Use a UTF-8 JSON object up to 1 MiB like [synthetic.json](../tools/site/synthetic.json). Only the listed fields are allowed. Keys and IDs must be unique within their respective objects and lists. Numeric inputs must be finite. Flags must be booleans.

- Required `places` holds up to 512 objects. Each has `area_id` (positive 32-bit unsigned integer), `visits` (0–32 records), optional `anchor` and optional `vertical`. An empty visit list allows an explicitly registered area for training or height comparison.
- Each reference visit has a distinct positive unsigned 64-bit `visit_id` and nonempty `signals`. Supply independent revisits with checked labels. Each signal list has at most 128 distinct local aliases matching `(wifi|cell|ble)_[g-z][a-z]{11}`. Use a private random mapping consistent across the catalog and observations. Supply only stable, discriminative transmitters. Never submit names, MACs, cell numbers, device IDs or network addresses. Syntax cannot establish anonymity or independence.
- `anchor` requires `reviewed`, WGS84 `latitude_deg` (−90 to 90), `longitude_deg` (−180 to 180) and `horizontal_error_m` (0.001–100000). Review must establish an independent device position bound covering the entire matched footprint. A transmitter's location alone is insufficient.
- `vertical` requires `calibrated` and `error_m` (0.001–10000), plus `terrain_msl_m`, nonempty `floors` or both. Each floor has a unique integer `floor` (−500 to 500) and reference `msl_m` at the measurement height. Up to 512 levels may have irregular spacing. Use one MSL datum for all heights (−12000 to 12000 m).
- Optional `routes` holds up to 128 objects with a positive unsigned 32-bit `route_id` and `rtt_ms`. Route IDs have a separate namespace with no mapping to places.

## Input and decisions

Supply UTF-8 JSONL on stdin, at most 65536 bytes per line excluding LF or CRLF. Every row has `type`, `measured_ms` and `received_ms` (unsigned 64-bit monotonic milliseconds). Additional required fields are listed below. Reject unknown, duplicate and missing fields, malformed data and backward receipts. Keep file order for receipt ties. Controls use identical measurement and receipt times. Future, over 5000 ms late, duplicate or backward measurements and samples at or before a reset boundary produce ticks. Ordering is tracked separately for scans, network, height and the shared training stream.

| Type | Additional fields | Behavior |
| --- | --- | --- |
| `scan` | `signals` | Compare a simultaneous scene with local visits. An empty scan is allowed. |
| `network` | `rtt_ms`, `vpn`, `roaming` | Tick with a separate route comparison. |
| `height` | `area_id`, `verified`, `msl_m`, `error_m` | Tick with optional local height diagnostics. Use catalog height and error ranges. |
| `training_grant` | None | Enable separate in-memory training from subsequent measurements. |
| `train`, `validate` | `area_id`, `verified`, `visit_id`, `signals` | Tick and evaluate a labeled visit. |
| `forget` | `area_id` | Drop pending and promoted training for this area. Keep consent. Emit reset. |
| `training_revoke`, `reset` | None | Drop all training and consent. Emit reset. |
| `tick` | None | Advance the replay clock. |

**Radio.** Any overlap with more than one area causes a hold, even if only one signal is shared. A catalog match requires at least two radio families together in one visit. Otherwise weak evidence produces a tick. A match yields `candidate` with numeric `area_id` unless two or more visits share at least two of the observed families through the same stable aliases across every visit, and a reviewed anchor has error at most 50 m. Only then does the adapter submit that exact horizontal `fix`. No altitude is inferred. Both types carry `source` set to `radio`.

**Network.** Supply three RTT values (0.01–60000 ms) in the same anonymous endpoint order as each route reference. VPN or roaming suppress comparison. If status is unknown, skip the sample. Select the lowest mean absolute difference only when it is at most 10 ms and beats any runner-up by more than 5 ms. Congestion, routing changes and unreported tunnels can still mislead. A route hint establishes no distance, position, country or floor.

**Height.** A registered area and `verified: true` assert independent, simultaneous confirmation of the correct building or terrain patch, datum and sensor calibration. Skip uncertain contexts. Require calibrated references and a sum of observation and reference errors at most 1 m. Report signed `above_terrain_m` when possible. Bridges, slopes and tunnels can separate terrain from the walking surface. Report a floor only if the entire uncertainty interval fits its ±1.25 m band and intersects no other band. Relative pressure changes alone cannot identify a building.

## Optional learning and privacy

Training starts off. With explicit separate permission, send `training_grant`, two `train` rows and one held-out `validate` row for the same registered area. Use strictly increasing positive visit IDs per area in the training stream. Each ID represents a distinct visit. Set `verified` only for a trustworthy independent label acquired at that measurement time. Never backfill an earlier scene from a later fix. The host must check visit independence, label quality and consent.

The intersection of both training scenes must retain two families. Validation must contain the entire intersection. A rival-area overlap or lost corroboration clears pending evidence. Only successful validation promotes a candidate signature for scans measured after promotion. All its signals must recur. Training cannot supply or modify a fix. Rejected updates leave any previous validated signature in place until forgotten or replaced.

Stop sending training data when permission ends. Flush host queues and deliver the withdrawal immediately. Forgetting or withdrawing resets downstream state to prevent retaining a learned candidate. Supplied static references survive these controls. To withdraw a static reference, remove it from the host catalog and start a fresh session. End the session and revoke core permission separately if positioning itself is withdrawn. No personal database is created. Dropping references cannot guarantee memory erasure or remove prior input, output or copies. Timestamps, local IDs, coordinates and reports can still identify visits. Keep them private.
