# Provenance — the distinct test face used by the per-item font family tests

`NotoSerif-Regular.ttf` is the **second, genuinely distinct** face used by the
text draw tests. The library's bundled face (`crates/unitas-render/assets/NotoSans-Regular.ttf`)
is a sans-serif; this fixture is a serif with different outlines, advance widths
and metrics, so a test that renders two labels with two families proves that
each item carried its own family to shaping instead of both labels sharing one
global selection.

| File | Source URL | Licence | SHA-256 |
| --- | --- | --- | --- |
| `NotoSerif-Regular.ttf` | https://raw.githubusercontent.com/notofonts/notofonts.github.io/main/fonts/NotoSerif/hinted/ttf/NotoSerif-Regular.ttf | SIL Open Font License 1.1 (`OFL.txt`, identical text to `crates/unitas-render/assets/OFL.txt`) | `19e72cd8d595fae5bd74a5206f5d938512e1183d4fed7abb1ec1be1d7efa5f88` |

Retrieved unmodified over HTTPS with `curl -fsSL`; the bytes were not
re-serialised, subsetted or altered. The family name the font itself declares
is `Noto Serif`; the repository's `OFL.txt` in this directory is the licence
that covers it and the bundled Noto Sans face.
