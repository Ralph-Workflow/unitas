# Marble Rush — URP 14.x variant (`samples/roll-a-ball-urp`)

The URP 14.x (Forward) variant of the Marble Rush sample
(`docs/product-specification/sample-games/01-marble-rush.md`, "Render
pipelines"): the same game, scenes, scripts, and input modes on the Universal
Render Pipeline instead of the Built-in Render Pipeline. The specification
ships the game in two otherwise identical variants, accepts both, and asks
that **each pipeline matches its own approved references** (REN-002,
REN-003), so this variant owns its own `References/` set instead of borrowing
the Built-in one.

The variant is a rename of the Built-in sample: the fourteen gameplay scripts
carry the namespace `Unitas.Samples.RollABall` instead of
`Unitas.Samples.MarbleRush`, the gameplay scene is `RollABall.unity` instead
of `MarbleRush.unity`, and the product name is `RollABallURP`
(`com.unitas.rollaballurp`). Everything else in `Assets/` is the Built-in
sample's content: of this project's 45 asset files, 21 are byte-identical to
`samples/marble-rush/Assets/`, 19 differ only in the URP property names of the
five materials or in the namespace and log prefix of the fourteen scripts,
the three scenes are the Built-in scenes with the Built-in sample's music
objects left out, and the two `Assets/Settings/` files are the URP pipeline
assets this variant adds.

## What differs from the Built-in variant

- `Packages/manifest.json` adds `com.unity.render-pipelines.universal`
  `14.0.11` (URP 14.x, the Unity 2022.3 line).
- `Assets/Settings/RollABallURP.asset` is the
  `UniversalRenderPipelineAsset` (Forward renderer, HDR, MSAA 2x, SRP
  batcher); `Assets/Settings/RollABallRenderer.asset` is its
  `UniversalRendererData` (`m_RenderingMode: 0`, Forward).
- `Assets/Materials/*.mat` target the URP Lit shader
  (`933532a4fcc9baf4fa0491de14d08ed7`) with URP property names
  (`_BaseMap`, `_BaseColor`, `_Smoothness`); emission on `Pickup` and
  `BoostPad` keeps `_EMISSION`. Material GUIDs are unchanged, so the scene
  files keep the same asset references as the Built-in variant.
- `ProjectSettings/QualitySettings.asset` points every quality level
  (Low/Medium/High) at the URP asset via `customRenderPipeline`.
- `ProjectSettings/GraphicsSettings.asset` sets `m_CustomRenderPipeline`
  to the URP asset (as a real 2022.3 URP project does).
- `ProjectSettings/ProjectSettings.asset` uses `productName: RollABallURP`
  and `com.unitas.rollaballurp`.

## What the samples lane demonstrates

`make verify-samples` runs eight of this project's scenarios in the scripting
host (`tools/verify_samples.py`): the open-and-inspect scenario, the quality
sweep and the six S8 checkpoint scenarios below. The six S8 checkpoint
scenarios pass with every checkpoint green; the open-and-inspect scenario
passes as before; the quality sweep's three approved references predate the
engine's current text rendering and no longer reproduce — see 'What is not
demonstrated'. The project's proof records and disabled-scenario reasons live
in `Scenarios/sample-proof.json`.

| Scenario | Lane step | Checkpoints | Evidence |
|---|---|---|---|
| `Scenarios/s1_open_and_inspect.scenario.json` | `urp_s1_open_and_inspect` | 6 of 6 | The project opens and runs: the scene loads twice, `Pickup_1` resolves at its serialized spot `(3, 0.75, 3)` after both opens, `PlayerBall` rests on the arena floor at `(0, 0.5, 0)`, the prefab variant resolves through its GUID (`[roll-a-ball] gold variant applied added=GoldAura value=PickupVisualGold`), and the frame count is 6. The scenario runs with `--repeat 2` and declares `absent_logs: ["unsupported", "Unsupported"]`, so an unsupported-feature log line fails the step. |
| `Scenarios/s8_quality_sweep.scenario.json` | `urp_s8_quality_sweep` | 3 of 3 (red today — see 'What is not demonstrated') | The three `render_capture` checkpoints compare the arena against the approved references below at `tolerance: 0.005`: `quality-low`, `quality-medium`, `quality-high`. The captures are the `wgpu` render-graph renders of `Assets/Scenes/RollABall.unity` at the Low, Medium and High levels this project's `QualitySettings.asset` declares. |
| `Scenarios/s8_title_checkpoint.scenario.json` | `s8_title_checkpoint` | 1 of 1 | The `title-screen` checkpoint captures the **title scene** (`Assets/Scenes/Title.unity`): the `MARBLE RUSH` title panel, the `SETTINGS` panel and the version line, with the attract ghost already running its route (`Attract ghost replay started`, `Attract ghost replay looped 1 steps 29`). The scenario loads `Title.unity` and ticks 2 + 24 + 80 frames, the pattern this project's own `Scenarios/attract_ghost.json` uses. The capture compares against the approved reference at `tolerance: 0.005`; the scenario runs with `--repeat 2`. |
| `Scenarios/s8_arena_countdown.scenario.json` | `s8_arena_countdown` | 2 of 2 | `countdown-2-logged` finds the `Countdown 2` line in the log, and `arena-at-countdown` captures the arena of `Assets/Scenes/RollABall.unity` at that moment (`Score 0`, `Combo x1`, `Time 0.0`) against the approved reference at `tolerance: 0.005`. The scenario runs with `--repeat 2`. |
| `Scenarios/s8_arena2_countdown.scenario.json` | `s8_arena2_countdown` | 2 of 2 | The same two checkpoints for `Assets/Scenes/Arena2.unity`: the `Countdown 2` line, and the second arena's picture against its own approved reference. The scenario runs with `--repeat 2`. |
| `Scenarios/s8_arena3_countdown.scenario.json` | `s8_arena3_countdown` | 2 of 2 | The same two checkpoints for `Assets/Scenes/Arena3.unity`: the `Countdown 2` line, and the third arena's picture against its own approved reference. The scenario runs with `--repeat 2`. |
| `Scenarios/s8_arena_x5_checkpoint.scenario.json` | `s8_arena_x5_checkpoint` | 2 of 2 | `multiplier_x5` finds the `Combo multiplier x5` line in the log after the scripted drive, and `arena-at-x5` captures that arena (`Score 15`, `Combo x5`, `Time 0.0`) against the approved reference at `tolerance: 0.005`. The scenario runs with `--repeat 2`. |
| `Scenarios/s8_results_gold_checkpoint.scenario.json` | `s8_results_gold_checkpoint` | 2 of 2 | `gold_collected` finds the `Gold pickup collected` line in the log, and `results-gold-medal` captures the arena with the gold medal run's HUD (`Score 40`, `Combo x5`, `Time 0.0`) against the approved reference at `tolerance: 0.005`. The scenario runs with `--repeat 2`. |

The nine approved references live in `References/`; their provenance, their
three-run byte-identity evidence and their inspection verdict are recorded in
`References/README.md`.

## What is not demonstrated

- **The other 40 scenarios of this project are not in any lane.** The
  project's `Scenarios/` directory holds 48 scenario files; the lane runs
  eight of them. The remaining 40 are copies of the Built-in sample's
  scenarios that were never wired into `tools/verify_samples.py` and have
  never been run by this project's own lane.
- **The quality sweep's three approved references no longer reproduce.** They
  were approved on 2026-11-28, and the engine's rich-text metrics have
  changed since, so a fresh capture of `Assets/Scenes/RollABall.unity` now
  differs from each of them by 3 682 (Low), 3 682 (Medium) and 3 679 (High)
  of 65 536 pixels — 5.6 %, above the 0.005 tolerance. Every differing pixel
  lies in the text region of the frame (the HUD's `Score` / `Combos` / `Time`
  lines and the `MARBLE RUSH` title text, `x` in 5..164, `y` in 5..155), and
  most of them differ by one unit in one colour channel: the glyphs are
  rasterised slightly differently. This is engine drift, not a defect of
  this variant: the Built-in sample's committed quality references differ
  from the same fresh capture by exactly the same pixel counts, so both
  samples' approved quality captures are stale. They need re-approving from
  fresh captures of this project's own runs; the three files are **not**
  re-approved here, because their approval record belongs to the session
  that added the URP variant to the lane.
- **The render-pipeline asset is not exercised by the engine's renderer, and
  the captures show it.** The three approved captures are byte-identical to
  the Built-in sample's three quality captures (0 of 65 536 pixels differ in
  each pair). The engine does resolve this project's URP asset — it reports
  the URP features it does not implement (the asset's MSAA request, Deferred
  and Forward+ rendering, renderer feature references, camera stacking) — but
  the render path is the same `wgpu` render graph for both pipelines, the
  shadow settings come from `QualitySettings.asset` either way, and the asset
  layer resolves the URP property names (`_BaseMap`, `_BaseColor`,
  `_Smoothness`) to the same albedo, colour and smoothness the Built-in
  materials declare. The six checkpoint captures approved for the S8
  scenarios are pixel-identical to the captures the Built-in variant's own six
  scenarios produce with the current engine (0 of 65 536 pixels differ in
  every pair), for the same reason. The reference set therefore proves that
  the URP variant renders the arena correctly and that the quality level
  changes the picture; it does **not** yet prove a pipeline difference,
  because the engine draws both pipelines the same way. A pipeline sweep
  needs either an engine change that renders the URP asset's own settings, or
  a URP-authored scene whose picture the Built-in variant cannot produce.
- **The headless editor host runs this project.** The lane's
  editor-host steps open a project through the editor CLI; this project's
  `Library/UnitasScriptAssemblies/Assembly-CSharp.dll` is present (the
  editor host compiled it on open), and the lane's editor-host list
  includes `Scenarios/s1_open_and_inspect.scenario.json`. Reproduced
  2026-11-28: `dotnet editor/Unitas.Editor/bin/Release/net8.0/Unitas.Editor.dll
  -batchmode -nographics -quit -runScenario
  samples/roll-a-ball-urp/Scenarios/s1_open_and_inspect.scenario.json`
  (repo root, `UNITAS_RUNTIME_LIBRARY=target/debug/libunitas_runtime.dylib`)
  exited 0 with every checkpoint passed.

## Deliberate divergences (this phase)

- **Music source not mirrored.** The Built-in sample's music source
  (per the specification's per-arena streaming music) is not copied here
  this phase; the URP variant keeps only the chimes
  (`BounceChime.ogg`, `CollectChime.wav`, `PickupChime.wav`). Add the
  music track when the Built-in source lands.
- **Generated state not mirrored.** `Library/` (compiled script assemblies)
  is regenerated on open, not copied.
