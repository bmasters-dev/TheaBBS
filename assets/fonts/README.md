# Bundled fonts

Only these fonts are used for drawing screens, never the caller's own, so
every caller sees the same picture (D-26). All are free to use, change and
pass on: SIL Open Font License 1.1, text in the `LICENSE-*.txt` beside them.
None of them reserves its name.

| Face (`Font(face: ...)`) | Font | Files | License | Source |
|---|---|---|---|---|
| `serif` | Liberation Serif | `LiberationSerif-*.ttf` | `LICENSE-Liberation.txt` | Liberation fonts 2.x |
| `sans` | Liberation Sans | `LiberationSans-*.ttf` | `LICENSE-Liberation.txt` | Liberation fonts 2.x |
| `mono` | Liberation Mono | `LiberationMono-*.ttf` | `LICENSE-Liberation.txt` | Liberation fonts 2.x |
| `logotype` | Cinzel (variable weight: Regular to Black) | `Cinzel-Variable.ttf` | `LICENSE-Cinzel.txt` | github.com/google/fonts `ofl/cinzel` |
| `script` | Great Vibes | `GreatVibes-Regular.ttf` | `LICENSE-GreatVibes.txt` | github.com/google/fonts `ofl/greatvibes` |
| `symbol` | Noto Sans Math | `NotoSansMath-Regular.ttf` | `LICENSE-NotoSansMath.txt` | github.com/google/fonts `ofl/notosansmath` |
| `dingbats` | Noto Sans Symbols 2 | `NotoSansSymbols2-Regular.ttf` | `LICENSE-NotoSansSymbols2.txt` | github.com/google/fonts `ofl/notosanssymbols2` |
| (fallback for pictures) | Noto Sans Symbols (variable weight) | `NotoSansSymbols-Variable.ttf` | `LICENSE-NotoSansSymbols.txt` | github.com/google/fonts `ofl/notosanssymbols` |

Liberation has the same letter widths as Times New Roman, Arial and Courier
New, so screens drawn with those fonts wrap where they used to. A character
missing from a face's font is taken from another bundled font.

Fetched 2026-12-13. Commercial fonts are not used: `logotype`, `script`
and `dingbats` are stand-ins under free licenses.
