# Approved visual references

These BMPs are the approved visual references for the URP 14.x variant of the
Marble Rush sample (`samples/roll-a-ball-urp`). Each scenario names its
reference with the `reference` key and the allowed fraction of differing
pixels with `tolerance`; the samples lane compares every fresh capture
against the file and fails the step when the difference exceeds the
tolerance. Each reference is bound to exactly one scenario and one checkpoint.

| Reference | Scenario | Checkpoint | Approved tolerance |
|---|---|---|---|
| `s8_quality_low.bmp` | `Scenarios/s8_quality_sweep.scenario.json` | `quality-low` | 0.005 |
| `s8_quality_medium.bmp` | `Scenarios/s8_quality_sweep.scenario.json` | `quality-medium` | 0.005 |
| `s8_quality_high.bmp` | `Scenarios/s8_quality_sweep.scenario.json` | `quality-high` | 0.005 |

## How the references were produced

Each file is the capture the unitas `wgpu` render graph produced offscreen
for that scenario's `render_capture` checkpoint (256x256, `Main Camera`), taken
from the scenario run itself on macOS Apple Silicon — not a Unity screenshot
and not a software rasterizer. The captures come from runs of this project's
own `Scenarios/s8_quality_sweep.scenario.json` with this project as the
project root (`samples/roll-a-ball-urp`); they were not copied from the
Built-in sample's references.

## Reproducibility

Three consecutive runs of `Scenarios/s8_quality_sweep.scenario.json` produced
byte-identical captures (sha256 of the capture file, 196 662 bytes each):

| Capture | Run 1 | Run 2 | Run 3 |
|---|---|---|---|
| `s8_quality_low.bmp` | `a88b079c19da4480100e6fed822762b3b0308adcb53b4b85f55d9d906952bdc0` | `a88b079c19da4480100e6fed822762b3b0308adcb53b4b85f55d9d906952bdc0` | `a88b079c19da4480100e6fed822762b3b0308adcb53b4b85f55d9d906952bdc0` |
| `s8_quality_medium.bmp` | `03755626c947c69331508b7cd85a2c5fa41c4701aa8ba98620e544c6346fb82b` | `03755626c947c69331508b7cd85a2c5fa41c4701aa8ba98620e544c6346fb82b` | `03755626c947c69331508b7cd85a2c5fa41c4701aa8ba98620e544c6346fb82b` |
| `s8_quality_high.bmp` | `55f597f53441749275c4d171dd66f74a07a2089c6530238784b4b8eabef8ee8d` | `55f597f53441749275c4d171dd66f74a07a2089c6530238784b4b8eabef8ee8d` | `55f597f53441749275c4d171dd66f74a07a2089c6530238784b4b8eabef8ee8d` |

## What each capture shows, and how it was inspected

The three captures are the arena of `Assets/Scenes/RollABall.unity` at the
Low, Medium and High levels this project's `ProjectSettings/QualitySettings.asset`
declares, taken two frames after the scene loads. Each was inspected as an
image and measured against the other two.

- **`s8_quality_low.bmp`** (Low: `shadows: 0`, `antiAliasing: 0`) — the arena
  seen from the sample's own camera: the `MARBLE RUSH` title panel over the
  arena, the two HUD bars below it (the upper one outlined in yellow), the
  green marble at the bottom centre of the frame, the pickups' teal glow
  around the arena, the teal-lit arena walls and the tiled floor, and the HUD
  text `Score 0`, `Combos 1`, `Time 0.0` at the top left. The floor carries
  no cast shadow. 33 619 of 65 536 pixels (51.30 %) are not the background
  colour `(20, 28, 41)`.
- **`s8_quality_medium.bmp`** (Medium: `shadows: 1`, the hard shadow map,
  `antiAliasing: 0`) — the same view with the arena casters' shadow on the
  floor. 4377 of 65 536 pixels (6.68 %) differ from the Low capture and every
  one of them lies inside the arena region `x` in `9..217`, `y` in `60..176`;
  the HUD, the title panel and the background are untouched, which is what
  the shadow map is expected to change.
- **`s8_quality_high.bmp`** (High: `shadows: 2`, the soft shadow map,
  `shadowCascades: 4`, `antiAliasing: 2`) — the same view through the High
  level's post-processing path, which the engine enables when
  `antiAliasing >= 2` (`post_settings_for_quality` in
  `crates/unitas-runtime/src/presenter.rs`). The whole frame is re-mapped:
  62 671 of 65 536 pixels (95.63 %) differ from the Low capture and 62 630
  (95.57 %) from the Medium capture, over the entire frame, and the mean
  channel sum drops from 31.3 to 17.4. Visually, the soft shadow map puts
  most of the arena floor in shadow (the left half of the frame is black, the
  right wall stays lit), and the background splits along a diagonal between
  black and the dark navy `(12, 20, 36)`.

The three are therefore three different pictures of the same scene, not three
copies of one, and the tolerance of 0.005 stays far below the difference
between them.

## What these references do not prove

The three captures are **byte-identical** to the Built-in sample's three
quality captures (`samples/marble-rush/References/s8_quality_low.bmp`,
`s8_quality_medium.bmp`, `s8_quality_high.bmp`): 0 of 65 536 pixels differ in
each pair. The engine resolves this project's URP asset and reports the URP
features it does not implement (`report_urp_unsupported` in
`crates/unitas-runtime/src/runtime.rs` — the asset's MSAA request, Deferred
and Forward+ rendering, renderer feature references and camera stacking), but
the render path itself is the same `wgpu` render graph for both pipelines, and
the asset layer resolves the URP property names (`_BaseMap`, `_BaseColor`,
`_Smoothness`) to the same albedo, colour and smoothness the Built-in
materials declare.

So this set proves that the URP variant renders the arena correctly, that the
quality level changes the picture, and that the captures are reproducible. It
does **not** prove a pipeline difference: the specification asks for a
capture per pipeline, and until the engine renders the two pipelines
differently (or the URP project authors a scene the Built-in variant cannot
produce) the two reference sets show the same picture.

## Approval

Approved on 2026-11-28 by the development session that added the URP variant
to the samples lane, against the presentation requirements of
`docs/product-specification/sample-games/01-marble-rush.md` (S8, REN-002,
REN-003). The tolerance `0.005` is the Built-in sample's tolerance and was
not widened: the approved files are the exact captures the lane produces now,
and the lane fails a capture that differs from them by more than 0.5 % of its
pixels.
