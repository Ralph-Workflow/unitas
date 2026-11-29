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

`make verify-samples` runs two of this project's scenarios in the scripting
host (`tools/verify_samples.py`), and both pass. The project's proof records
and disabled-scenario reasons live in
`Scenarios/sample-proof.json`.

| Scenario | Lane step | Checkpoints | Evidence |
|---|---|---|---|
| `Scenarios/s1_open_and_inspect.scenario.json` | `urp_s1_open_and_inspect` | 6 of 6 | The project opens and runs: the scene loads twice, `Pickup_1` resolves at its serialized spot `(3, 0.75, 3)` after both opens, `PlayerBall` rests on the arena floor at `(0, 0.5, 0)`, the prefab variant resolves through its GUID (`[roll-a-ball] gold variant applied added=GoldAura value=PickupVisualGold`), and the frame count is 6. The scenario runs with `--repeat 2` and declares `absent_logs: ["unsupported", "Unsupported"]`, so an unsupported-feature log line fails the step. |
| `Scenarios/s8_quality_sweep.scenario.json` | `urp_s8_quality_sweep` | 3 of 3 | The three `render_capture` checkpoints compare the arena against the approved references below at `tolerance: 0.005`: `quality-low`, `quality-medium`, `quality-high`. The captures are the `wgpu` render-graph renders of `Assets/Scenes/RollABall.unity` at the Low, Medium and High levels this project's `QualitySettings.asset` declares. |

The three approved references live in `References/`; their provenance, their
three-run byte-identity evidence and their inspection verdict are recorded in
`References/README.md`.

## What is not demonstrated

- **The other 46 scenarios of this project are not in any lane.** The
  project's `Scenarios/` directory holds 48 scenario files; the lane runs two
  of them. The remaining 46 are copies of the Built-in sample's scenarios
  that were never wired into `tools/verify_samples.py` and have never been
  run by this project's own lane.
- **Six of the seven S8 visual checkpoints still name a reference file that
  does not exist.** `Scenarios/s8_title_checkpoint.scenario.json`,
  `s8_arena_countdown.scenario.json`, `s8_arena2_countdown.scenario.json`,
  `s8_arena3_countdown.scenario.json`, `s8_arena_x5_checkpoint.scenario.json`
  and `s8_results_gold_checkpoint.scenario.json` each declare a
  `../References/*.bmp` that is not in this directory, so running them fails
  their `render_capture` checkpoint with `reference image not found`. Only
  the quality sweep's three references are approved. The Built-in sample's
  equivalent captures are **not** reused here: the specification asks for a
  reference per pipeline, and a file copied from the other pipeline would
  prove nothing about this one.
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
  materials declare. The reference set therefore proves that the URP variant
  renders the arena correctly and that the quality level changes the
  picture; it does **not** yet prove a pipeline difference, because the
  engine draws both pipelines the same way. A pipeline sweep needs either an
  engine change that renders the URP asset's own settings, or a
  URP-authored scene whose picture the Built-in variant cannot produce.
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
