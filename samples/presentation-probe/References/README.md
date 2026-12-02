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
samples the listener spectrum and output data every frame.

## UI fixtures

`Assets/Scenes/UiEvents.unity` holds a `ProbeCanvas` with two buttons,
`ProbeButtonA` and `ProbeButtonB`, each carrying the `ProbeUi` component that
implements the pointer handler interfaces. The canvas uses a reference
resolution of 800 by 600, so `ProbeButtonA` covers the screen rectangle from
160 to 320 pixels and `ProbeButtonB` the rectangle from 480 to 640 pixels at
the vertical centre.
