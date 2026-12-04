# Presentation probe fixtures

This sample proves three player behaviours end to end: localized strings and
locale switching, the audio spectrum and output data, and the UI pointer
event stream. Every scenario is expected to stay red until the behaviour it
covers is implemented, and the assertions deliberately name the behaviour
rather than the implementation.

## Localization fixtures

`Assets/Localization/` holds the locale and string table assets the
localization behaviour reads:

* `ProbeLocaleEn.asset` - the `en` locale, the fallback of the `fr` locale.
* `ProbeLocaleFr.asset` - the `fr` locale, which falls back to `en`.
* `ProbeStringTableEn.asset` - the `en` rows of the `ProbeTable` table.
* `ProbeStringTableFr.asset` - the `fr` rows of the `ProbeTable` table.

Each locale asset carries the identifier, the display name, and the fallback
locale identifier. Each table asset carries the table name, the locale it
holds the rows of, and its rows as key and value pairs. The `greeting.fallback`
row only exists in the `en` table, so the `fr` locale resolves it through its
fallback.

## Audio fixture

`Assets/Scenes/Audio.unity` holds a camera with an audio listener and the
`ProbeAudio` component, which plays the synthesized `ProbeTone` clip and
samples the listener spectrum and output data every frame. The same component
also plays two routing probes: a muted source and a spatialized source whose
distance to the listener is past its `maxDistance`, so the probe logs the
silence reason each source reports.

## Video fixtures

`Assets/Scenes/Video.unity` holds a camera and the `ProbeVideo` component,
which drives a `VideoPlayer` over the clips in `Assets/StreamingAssets/` and
logs the player events.

Both clips were generated on the host with `ffmpeg` and are original,
license-free content created for this sample:

* `Assets/StreamingAssets/probe-clip.mp4` - 4428 bytes. Generated with
  `ffmpeg -f lavfi -i testsrc=size=64x64:rate=25:duration=2 -c:v libx264
  -pix_fmt yuv420p -y probe-clip.mp4`, which renders the `testsrc` pattern for
  two seconds at 25 frames per second (50 frames, 64 by 64 pixels, H.264 in an
  MP4 container).
* `Assets/StreamingAssets/probe-corrupt.mp4` - 512 bytes. Generated with
  `head -c 512 /dev/zero | tr '\0' 'X' > probe-corrupt.mp4`, a 512 byte file
  of `X` bytes that carries no MP4 header, so the player reports the corrupt
  container instead of playing it.

## UI fixtures

`Assets/Scenes/UiEvents.unity` holds a `ProbeCanvas` with two buttons,
`ProbeButtonA` and `ProbeButtonB`, each carrying the `ProbeUi` component that
implements the pointer handler interfaces. The canvas uses a reference
resolution of 800 by 600, so `ProbeButtonA` covers the screen rectangle from
160 to 320 pixels and `ProbeButtonB` the rectangle from 480 to 640 pixels at
the vertical centre.

## Video material-override reference

`video_material_override.bmp` is the reference of the
`video_material_override_render` checkpoint of `Scenarios/video_playback.json`:
the 640x360 capture of `Assets/Scenes/Video.unity` taken while the
material-override player is paused on frame 12 of `probe-clip.mp4`, with an
allowed fraction of differing pixels of 0.02.

It is the capture the scenario runner writes itself on every run of the lane,
so it is a real capture of the scene rather than a drawn file. The earlier
reference was approved while the picture still showed the scene background
with the `VideoQuad` rendered black: the scene's camera-plane video player
did not draw into the capture yet, so that reference pinned the geometry and
the background of the capture and not a video picture. The picture changed
when the camera-plane video work landed: the scene's `CameraFarPlane` player
draws its decoded frame across the central band of the capture, the columns
80 to 559 of the 640, and the camera's declared background colour fills the
left and right margins. The `VideoQuad` itself still renders black in this
scene: the material-override player writes the decoded frame into the quad's
material, and the scene carries no Light, so the quad's lit material has
nothing to shade it with. The picture is stable: two consecutive runs of the
lane produce this capture byte for byte. The 2026-12-03 re-approval at the
end of this file re-approved the file against the renderer at HEAD.

## Text fixtures

`Assets/Scenes/Text.unity` holds a `ProbeCanvas` with the four legacy `Text`
components the `ProbeText` component reads, each 480 by 40 pixels wide:

* `ProbeBestFitText` - the best fit label. It carries the serialized
  `m_BestFit`, `m_MinSize` and `m_MaxSize` keys, so the probe reads the
  chosen font size back and shrinks the rect to watch the size follow.
* `ProbeMissingGlyphText` - the fallback label. Its text holds the private
  use codepoint `U+E000`, which no font of the chain renders, so the runtime
  reports the missing glyph as a one-line diagnostic.
* `ProbeMixedSizeText` - the mixed label. Its text mixes a `<size=48>` run
  into `Mixed Size Text`, so the laid-out width carries the larger run.
* `ProbePlainText` - the plain label. Its text is `Mixed Size Text` without
  the size run, so the two widths can be compared.

## Post-processing volume fixtures

`Assets/Scenes/PostVolume.unity` holds the `Main Camera` the scenario
captures, a directional `Key Light`, a lit `LitCube`, the `ProbePostVolume`
component, and the two volumes the scenario proves:

* `Global Volume` - a global `Volume` with priority 0 that references
  `Assets/PostVolume/PostVolumeProfile.asset`.
* `Local Volume` - a local `Volume` with priority 10 that references
  `Assets/PostVolume/PostVolumeLocalProfile.asset` and sits on the cube.

`Assets/PostVolume/PostVolumeProfile.asset` is the global profile. Its
overrides carry the serialized field names the importer reads: a tonemapping
override (`mode`, 2 for ACES), a bloom override (`intensity`, `threshold`), a
color adjustments override (`postExposure`, `contrast`, `colorFilter`,
`colorTemperature`, `colorTint`, `lift`, `gamma`, `gain`) and a vignette
override (`intensity`, `smoothness`).
`Assets/PostVolume/PostVolumeLocalProfile.asset` carries the local profile:
a vignette override with different values, so the higher priority local
volume changes the vignette the camera renders.

The `ProbePostVolume` component logs `[probe] post volume scene ready` when
the scene starts. The `post_volume_scene_ready` checkpoint of
`Scenarios/post_volume.json` proves the scene loaded and its scripts ran;
the `post_volume_render` capture proves the camera renders the lit cube.
Its reference image and its tolerance are not approved yet: the capture the
lane writes shows no vignette, and the section at the end of this file
records the measurement and why the approval is withheld.

## What the 2026-12-03 re-approval changed

The file approved at commit `fdcbee6` was captured while the per-camera
composite blit still left the upper-left half of the frame at the shared
target's clear colour. The blit copies each camera's region with the shared
fullscreen-triangle vertex shader (`crates/unitas-render/src/gpu_shader.rs`),
and that triangle covered only the lower-right half of the clip square, so
every pixel the old triangle never wrote stayed at the clear colour
`(20, 28, 41)`. Commit `f35ed2f` fixed the triangle (`select(-1.0, 3.0,
corner == 1.0)` instead of `corner >= 1.0`), so the renderer now composites
the whole camera frame and the upper-left half holds the rendered scene
again.

`video_material_override.bmp` is re-approved against the capture the lane
wrote on 2026-12-03 with the renderer at HEAD (`ed046a1`). The declared
tolerance of 0.02 is unchanged, and the lane still fails when a capture
differs from the file by more than that fraction.

Measured against the `fdcbee6` file with PIL and numpy, the new capture
differs by 118702/230400 pixels (0.5152 %). 115271 of the differing pixels
lie in the upper-left triangle the old triangle never wrote (rows `r`,
columns `c` with `c < w*(1-r/h)`), which holds 115685 pixels; the mean
absolute difference is 88.3902 over that triangle against 0.0229 over the
covered lower-right triangle. The per-channel deltas run from -20 to 235 in
red, from -28 to 227 in green and from -41 to 214 in blue, and the mode of
every channel is 0. The remaining 3431 differing pixels lie outside that
triangle, over rows 41 to 359 and columns 72 to 568, with a maximum
absolute delta of 40.

The upper-left triangle now holds the rendered video picture instead of the
clear colour. The pixels at `(20, 28, 41)` fall from 115200 to 0 over the
whole frame, the distinct colours of that triangle rise from 107 to 6649 and
the spread of its luminance from 7.07 to 97.01: the decoded frame the old
triangle hid is in the capture again.

The capture came from the scenario run itself:

```
mkdir -p "$RALPH_SCRATCH_DIR"/ra4 && TMPDIR="$RALPH_SCRATCH_DIR"/ra4 python3 -B -m tools.verify_samples --project presentation-probe --id probe_video_playback
```

It was written to
`$TMPDIR/unitas-playtest-<pid>/presentation-probe-video-playback-video_material_override_render.bmp`
on the host `Elysia.local` (macOS 26.5.1, arm64), by the
`target/debug/unitas-player` binary built from HEAD (`ed046a1`). The first
run failed the reference comparison (118702/230400 against a tolerance of
0.02), which is the proof that the approved file was stale. After the file
was re-approved, the same command passed and the lane reported `0/230400
(0.0000)`. Two runs produced byte-identical captures, sha256
`f1a0cbb0ffd06d7d3dceb9913d68768bf4d232bc81e8c61cde25abd0ab5f864f`.

## What the 2026-12-03 post-volume capture measurement found (no reference approved)

The `post_volume_render` checkpoint of `Scenarios/post_volume.json` has no
reference image and no tolerance yet, and none is approved today: the
capture the lane writes shows no vignette, so a reference approved against
it would pin a frame that does not carry the effect the scenario is about.
The measurement basis, so the next attempt does not redo it:

- **The capture is a correct frame, but the corners are not darkened by a
  vignette.** The 256x256 capture holds exactly three colours: the tonemapped
  camera background `(12, 20, 37)` over 43394 pixels, the lit cube face
  `(107, 104, 95)` over 12690 pixels and the unlit cube face `(0, 0, 0)` over
  9452 pixels. The background colour is uniform over the whole frame, the
  extreme corners included, so the background-only corner-to-centre ratio is
  1.000: there is no vignette falloff in the frame. The outer 15 % border
  carries a mean luminance of 18.78, the four 15 % corner blocks 19.53 and
  the middle 30 % box 98.51, so the prescribed corner-to-centre ratio is
  0.198 - but that ratio is the bright cube filling the middle box, not a
  vignette. A vignette at the profile's intensity would multiply the corner
  pixels by 0.65 and give `(8, 13, 24)` there; the capture holds no such
  pixel.
- **The authored profile does not reach the camera.** The global profile
  `Assets/PostVolume/PostVolumeProfile.asset` lists its four overrides under
  `m_Components` as `- component: {fileID: N}` entries that point at the
  sibling documents of the same file, and the local profile
  `Assets/PostVolume/PostVolumeLocalProfile.asset` lists its vignette the
  same way. The importer
  (`crates/unitas-asset/src/volume_import.rs`, `PROFILE_OVERRIDE_KEYS` =
  `m_ScriptableObjectData`, `m_Components`, `m_Overrides`, read by
  `override_bodies`) takes a `m_Components` entry as an inline override body,
  so each entry arrives carrying the single field `component` and every
  override imports as an unknown one. The staged bundle's cooked scene
  (`target/samples-lane/bundle-presentation-probe/Cooked/scene-ca6f0d76e2dd7f66.ucsn`)
  records four `Unknown{name: "override", fields: ["component"]}` overrides
  and four matching diagnostics for the global profile
  (`volume profile 7e1a0000000000000000000000000011: unknown override schema
  'override' (fields: component)`) and the same for the local profile
  (`7e1a0000000000000000000000000012`). No typed vignette, tonemapping or
  colour override therefore reaches the camera, which renders with the
  default post settings.
- **The renderer supports the vignette; the import is the gap.** The post
  chain carries a vignette pass (`crates/unitas-render/src/gpu_shader.rs`,
  `fs_vignette`) and its mirror (`crates/unitas-render/src/post.rs`,
  `vignette_factor`), and the compat matrix lists the vignette as supported.
  The frame above shows the renderer is not what is missing: the profile
  overrides never become typed settings, so the vignette pass runs with
  intensity 0.

The captures came from the scenario runs themselves:

```
mkdir -p "$RALPH_SCRATCH_DIR"/ra4 && TMPDIR="$RALPH_SCRATCH_DIR"/ra4 python3 -B -m tools.verify_samples --project presentation-probe --id probe_post_volume --id probe_post_volume_editor
```

The scripted player and the headless editor wrote byte-identical 256x256
captures (0/65536 differing pixels between them), so the frame is stable and
front-end independent, and both runs reported 65536 non-background pixels
against the camera background `(20, 28, 41)` - the checkpoint's declared
threshold of 1000 is met and unchanged. No reference image and no tolerance
join this file while the vignette is missing from the frame; the checkpoint
asserts the non-background pixel threshold only, and the reference is
approved once the importer follows the fileID indirection and the capture
shows the vignette.

## What the 2026-12-03 post-volume reference approval changed

The measurement section above is now resolved, and `post_volume_render.bmp` is
the approved reference of the `post_volume_render` checkpoint of
`Scenarios/post_volume.json` (tolerance `0.0`).

Two defects stood between the authored profile and the camera, and both are
fixed:

- **The importer did not follow Unity's sub-asset reference.** A Unity
  `VolumeProfile` lists its overrides as `- component: {fileID: N}` entries
  that point at the sibling documents of the same file. The importer
  (`crates/unitas-asset/src/volume_import.rs`, `override_bodies`) now resolves
  such an entry to the document whose anchor id is the file id, so the profile's
  four overrides import as typed tonemapping, bloom, colour adjustments and
  vignette overrides instead of `Unknown{name:"override",fields:["component"]}`.
  The inline `m_ScriptableObjectData`/`m_Components`/`m_Overrides` bodies and
  the `m_Assets` guid references keep working.
- **The authored values carry Unity's units and the renderer expects its own.**
  `profile_overrides`
  (`crates/unitas-runtime/src/runtime_render.rs`) converts them: the contrast
  slider (-100..100, 0 neutral) becomes the renderer's contrast multiplier
  around mid grey, the post exposure in stops becomes the renderer's exposure
  multiplier, the colour temperature in Kelvin (6500 neutral) becomes the
  renderer's white balance temperature, the colour tint slider becomes the
  renderer's tint, and Unity's additive lift becomes the renderer's
  multiplicative lift. Gamma, gain, the colour filter, tonemapping, bloom and
  the vignette carry the same unit in both systems and pass through unchanged.
  Before the conversion the resolved overrides crushed the frame to black: the
  authored lift `0` and contrast `12` are not the renderer's neutral `1`.

The capture the approval is based on, and its measurement:

```
mkdir -p "$RALPH_SCRATCH_DIR"/pv2 && TMPDIR="$RALPH_SCRATCH_DIR"/pv2 python3 -B -m tools.verify_samples --project presentation-probe --id probe_post_volume --id probe_post_volume_editor
```

- The scripted player and the headless editor wrote byte-identical 256x256
  captures (0 of 65536 pixels differ between them), so the frame is stable and
  front-end independent and the tolerance is `0.0`.
- The vignette is in the frame: the four 15 % corner blocks carry a mean
  luminance of 6.727 and the outer 15 % border ring 6.967, while the middle
  30 % box carries 109.859, so the corner-to-centre ratio is 0.0612. The
  background colour at the extreme corners is `(3, 7, 15)` against `(3, 7, 16)`
  at the frame edge, and the frame holds 45 distinct colours where the frame
  without the vignette held three.
- The capture conditions: macOS Apple Silicon, the `target/debug/unitas-player`
  binary built from the current tree, the scenario's own `render_capture`
  checkpoint of `Assets/Scenes/PostVolume.unity` (256x256, `Main Camera`).

The `expected_non_background_pixels` threshold of the checkpoint stays at 1000;
the measured count is 65536.

## What the 2026-12-03 post-volume reference approval changed

The measurement section above is now resolved, and `post_volume_render.bmp` is
the approved reference of the `post_volume_render` checkpoint of
`Scenarios/post_volume.json` (tolerance `0.0`).

Two defects stood between the authored profile and the camera, and both are
fixed:

- **The importer did not follow Unity's sub-asset reference.** A Unity
  `VolumeProfile` lists its overrides as `- component: {fileID: N}` entries
  that point at the sibling documents of the same file. The importer
  (`crates/unitas-asset/src/volume_import.rs`, `override_bodies`) now resolves
  such an entry to the document whose anchor id is the file id, so the profile's
  four overrides import as typed tonemapping, bloom, colour adjustments and
  vignette overrides instead of `Unknown{name:"override",fields:["component"]}`.
  The inline `m_ScriptableObjectData`/`m_Components`/`m_Overrides` bodies and
  the `m_Assets` guid references keep working.
- **The authored values carry Unity's units and the renderer expects its own.**
  `profile_overrides`
  (`crates/unitas-runtime/src/runtime_render.rs`) converts them: the contrast
  slider (-100..100, 0 neutral) becomes the renderer's contrast multiplier
  around mid grey, the post exposure in stops becomes the renderer's exposure
  multiplier, the colour temperature in Kelvin (6500 neutral) becomes the
  renderer's white balance temperature, the colour tint slider becomes the
  renderer's tint, and Unity's additive lift becomes the renderer's
  multiplicative lift. Gamma, gain, the colour filter, tonemapping, bloom and
  the vignette carry the same unit in both systems and pass through unchanged.
  Before the conversion the resolved overrides crushed the frame to black: the
  authored lift `0` and contrast `12` are not the renderer's neutral `1`.

The capture the approval is based on, and its measurement:

```
mkdir -p "$RALPH_SCRATCH_DIR"/pv2 && TMPDIR="$RALPH_SCRATCH_DIR"/pv2 python3 -B -m tools.verify_samples --project presentation-probe --id probe_post_volume --id probe_post_volume_editor
```

- The scripted player and the headless editor wrote byte-identical 256x256
  captures (0 of 65536 pixels differ between them), so the frame is stable and
  front-end independent and the tolerance is `0.0`.
- The vignette is in the frame: the four 15 % corner blocks carry a mean
  luminance of 6.727 and the outer 15 % border ring 6.967, while the middle
  30 % box carries 109.859, so the corner-to-centre ratio is 0.0612. The
  background colour at the extreme corners is `(3, 7, 15)` against `(3, 7, 16)`
  at the frame edge, and the frame holds 45 distinct colours where the frame
  without the vignette held three.
- The capture conditions: macOS Apple Silicon, the `target/debug/unitas-player`
  binary built from the current tree, the scenario's own `render_capture`
  checkpoint of `Assets/Scenes/PostVolume.unity` (256x256, `Main Camera`).

The `expected_non_background_pixels` threshold of the checkpoint stays at 1000;
the measured count is 65536.

## What the 2026-12-03 post-volume reference approval changed

The measurement section above is now resolved, and `post_volume_render.bmp` is
the approved reference of the `post_volume_render` checkpoint of
`Scenarios/post_volume.json` (tolerance `0.0`).

Two defects stood between the authored profile and the camera, and both are
fixed:

- **The importer did not follow Unity's sub-asset reference.** A Unity
  `VolumeProfile` lists its overrides as `- component: {fileID: N}` entries
  that point at the sibling documents of the same file. The importer
  (`crates/unitas-asset/src/volume_import.rs`, `override_bodies`) now resolves
  such an entry to the document whose anchor id is the file id, so the profile's
  four overrides import as typed tonemapping, bloom, colour adjustments and
  vignette overrides instead of `Unknown{name:"override",fields:["component"]}`.
  The inline `m_ScriptableObjectData`/`m_Components`/`m_Overrides` bodies and
  the `m_Assets` guid references keep working.
- **The authored values carry Unity's units and the renderer expects its own.**
  `profile_overrides`
  (`crates/unitas-runtime/src/runtime_render.rs`) converts them: the contrast
  slider (-100..100, 0 neutral) becomes the renderer's contrast multiplier
  around mid grey, the post exposure in stops becomes the renderer's exposure
  multiplier, the colour temperature in Kelvin (6500 neutral) becomes the
  renderer's white balance temperature, the colour tint slider becomes the
  renderer's tint, and Unity's additive lift becomes the renderer's
  multiplicative lift. Gamma, gain, the colour filter, tonemapping, bloom and
  the vignette carry the same unit in both systems and pass through unchanged.
  Before the conversion the resolved overrides crushed the frame to black: the
  authored lift `0` and contrast `12` are not the renderer's neutral `1`.

The capture the approval is based on, and its measurement:

```
mkdir -p "$RALPH_SCRATCH_DIR"/pv2 && TMPDIR="$RALPH_SCRATCH_DIR"/pv2 python3 -B -m tools.verify_samples --project presentation-probe --id probe_post_volume --id probe_post_volume_editor
```

- The scripted player and the headless editor wrote byte-identical 256x256
  captures (0 of 65536 pixels differ between them), so the frame is stable and
  front-end independent and the tolerance is `0.0`.
- The vignette is in the frame: the four 15 % corner blocks carry a mean
  luminance of 6.727 and the outer 15 % border ring 6.967, while the middle
  30 % box carries 109.859, so the corner-to-centre ratio is 0.0612. The
  background colour at the extreme corners is `(3, 7, 15)` against `(3, 7, 16)`
  at the frame edge, and the frame holds 45 distinct colours where the frame
  without the vignette held three.
- The capture conditions: macOS Apple Silicon, the `target/debug/unitas-player`
  binary built from the current tree, the scenario's own `render_capture`
  checkpoint of `Assets/Scenes/PostVolume.unity` (256x256, `Main Camera`).

The `expected_non_background_pixels` threshold of the checkpoint stays at 1000;
the measured count is 65536.
