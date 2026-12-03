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
so it is a real capture of the scene rather than a drawn file. At the time of
approval the picture shows the scene background with the `VideoQuad` rendered
black: the decoded frame does not reach the quad yet, so the reference pins
the geometry and the background of the capture and not the video picture.
Re-approve the file once the decoded frame is visible on the quad.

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
the `post_volume_render` capture proves the camera renders the lit cube with
the volume effects applied. The capture's reference image and its tolerance
are added when the capture is approved.
