# Approved visual references

These BMPs are the approved visual references for the 2d-platformer sample's
render-capture checkpoints. Each scenario names its reference with the
`reference` key and the allowed fraction of differing pixels with `tolerance`;
the samples lane compares every fresh capture against the file and fails the
step when the difference exceeds the tolerance.

| Reference | Scenario | Checkpoint | Capture size | Approved tolerance |
|---|---|---|---|---|
| `rootway_render.bmp` | `rootway_render.json` | `rootway-frame` | 320x180 | 0.0 |
| `hud_render.bmp` | `hud_render.json` | `hud-frame` | 640x360 | 0.0 |

## How the references were produced

Each file is the capture the unitas render graph produced offscreen for that
scenario's `render_capture` checkpoint (`Main Camera`, the camera's background
colour), taken from the scenario run itself on macOS Apple Silicon — not a
Unity screenshot and not a software rasterizer.

The captures are reproducible. Two consecutive runs of `hud_render.json`
produced byte-identical BMPs, and the lane runs every scenario twice
(`--repeat 2`), so a run whose capture disagrees with its own first run fails
the step.

The HUD text is shaped and drawn through the engine's bundled font
(`crates/unitas-render/src/glyphs.rs`, `BUNDLED_FONT`), so the letterforms do
not depend on the fonts installed on the machine that produced the capture.

## What the 2026-12-01 approval changed

`rootway_render.bmp` was re-approved on 2026-12-01 because the scene gained a
HUD: `Assets/Scenes/Rootway.unity` now carries a `HudCanvas` (screen-space
overlay, `CanvasScaler` reference resolution 320x180) with an `EmberBadge`
image and an `EmberLabel` text. Against the prior approved file, the new
capture differs by 276/57600 pixels (0.48 %) — the badge and the label; the
rest of the frame is unchanged.

The declared tolerance of 0.0 is unchanged. The approved file is the exact
capture the lane produces today, and the lane still fails when a capture
differs from it by any pixel.

`hud_render.bmp` is a new approval. It captures the same scene at 640x360, so
the canvas scaler doubles the HUD and the check proves the HUD is laid out and
scaled with the capture resolution, not drawn at a fixed size.

## What the 2026-12-02 approval changed

Both references were re-approved on 2026-12-02 because the scene gained the
S6 content: `Assets/Scenes/Rootway.unity` now carries `Checkpoint_2` and
`Ember_3` beside the existing `ThornHazard`.

`rootway_render.bmp` differs from the 2026-12-01 approved file by 4/57600
pixels (0.0069 %) - the new `Ember_3` sprite at (287, 105)-(288, 106), drawn
dimmed as `(134, 39, 0)`. The frame still holds 29 046 non-background pixels
against the black background.

`hud_render.bmp` differs by 36/230400 pixels (0.0156 %) - the same `Ember_3`
at (573, 209)-(578, 214) with its glow, the centre pixels `(255, 118, 0)`.
The frame holds 116 064 non-background pixels.

The declared tolerances of 0.0 are unchanged. The approved files are the
exact captures the lane produces today, and the lane still fails when a
capture differs from either of them by any pixel.

## What the 2026-12-03 approval changed

The renderer now culls the back faces of the scene's backdrop, so the region
the backdrop used to cover shows the camera's declared background colour
instead. `rootway_render.bmp` and `hud_render.bmp` are re-approved against the
captures the lane wrote on 2026-12-03; the tolerances are unchanged.

In `hud_render.bmp` the frame keeps the same 112 927 background-quad pixels
and the same HUD pixels as the 2026-12-02 approval, and the 114 294 pixels
that used to hold the black back face now hold the camera's declared
background `(20, 28, 41)`.
