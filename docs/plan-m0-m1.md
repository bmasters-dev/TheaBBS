# Work plan: M0 (foundations) and M1 (screens on screen)

Status: draft, 2026-12-13. Built on the decisions in `DECISIONS.md` (D-04 rustup, D-07 local git, D-24 egui, D-25 tiny-skia + cosmic-text, D-26 fonts, D-39 screen packages). Each step ends with something checkable.

## M0 Foundations

**Status: done 2026-12-13.** All five steps; `scripts/check.sh` passes (fmt, clippy with warnings as errors, tests, cargo audit, prototype tests). The toolchain is pinned to 1.99.0 exactly rather than the moving stable channel. License: private, all rights reserved.

| Step | Work | Done when |
|---|---|---|
| 0.1 | `git init` in `RetroBBS/`; `.gitignore` (target/, local test data) | first commit contains `docs/` and `prototypes/` |
| 0.2 | Cargo workspace with empty crates: `retrobbs-screen`, `retrobbs-render`, `retrobbs-expr`, `retrobbs-proto`, `retroview`, `retrobbsd`, `retroterm`, `retrobbs-admin` | `cargo build` succeeds |
| 0.3 | `rust-toolchain.toml` pinning the stable channel; `rustfmt.toml`; workspace lints (clippy warnings fail the build, `unsafe_code = "forbid"` except where documented) | `cargo clippy --workspace` is clean |
| 0.4 | `scripts/check.sh`: fmt check, clippy, tests, `cargo audit` | the script passes |
| 0.5 | License headers and `README.md` for the repository | |

## M1 Screens on screen

### 1.1 `retrobbs-screen`: the format

**Status: done 2026-12-13.** Types for the whole format (including Arc, Pie, Chord, Bezier, Dots, `note`, menu `If`s and field patterns), packed and unpacked packages with size caps and path checks, `pack`/`unpack`, the checker (problems reported as `items[3].actions[1]: …`), placeholders and `&` hot keys parsed before values are filled in, and the resolver with control numbers, asset hashes and per-package includes. 20 tests. Condition checking is a non-empty test until `retrobbs-expr` (M3).

- Types for everything in `screen-format.md`, starting from `prototypes/screen-types/`.
- Loader: packed (zip) and unpacked (folder) screen packages (**D-39**), RON with implicit `Some`; error messages with file, line and column. `pack` and `unpack` functions for `retrobbs-admin` later.
- Checks after loading: every `Goto` target exists (given a screen directory), every asset exists inside the package (or resolves, for `shared:`), the package is within its size caps and has no unsafe paths, hot keys are not reserved keys, `If` expressions are at least non-empty (full checking waits for `retrobbs-expr` in M3), item `id`s are unique, form `Field` ids are unique.
- `Include` expansion with cycle detection.
- `ResolvedScreen` types (`protocol.md` §7.1), and a resolver that takes a "facts" callback for conditions and a "values" callback for placeholders. M1 uses simple stand-ins; M3 plugs in `retrobbs-expr`.
- **Done when**: every example in `screen-format.md` loads (test reads the spec file), and a set of deliberately broken screens gives the right error at the right line.

### 1.2 `retrobbs-render`: drawing

**Status: done 2026-12-13.** `Renderer::render` draws every item kind and fill kind (the named pattern bitmaps are placeholders, `ISSUES.md` #2), Raised/Flat/Hotspot/image buttons with hover, pressed and focus, fields (text, password, choice, check, multi-line) and cards. Returns the picture, control rectangles and warnings. Golden tests in `crates/retrobbs-render/tests/golden/`; accept new pictures with `RETROBBS_ACCEPT_GOLDEN=1 cargo test -p retrobbs-render`. `ttf-parser` (via cosmic-text) is flagged unmaintained; ignored in `.cargo/audit.toml` with a review note.

- Input: a `ResolvedScreen`, an asset source, a target size in pixels. Output: an RGBA image, plus the pixel rectangles of each control for hit testing.
- Scale and center the canvas, fill the margins with the background (`screen-format.md` §6.5).
- Shapes with tiny-skia: pens (width rules, dash styles), fills (solid, hatch, named patterns as 8×8 tiles, gradients), arcs, pies, chords, polygons with even-odd or winding fill, Béziers.
- Text: cosmic-text with only the bundled fonts loaded; glyph outlines drawn through tiny-skia (start from `prototypes/render/src/main.rs`, `text_path`); alignment, wrapping, shadow, raised and lowered looks, rotation.
- Images: decode with `image`, fit modes, rounded corners, opacity; animated GIF and WebP first frame only (animation is M2 or later).
- Buttons: Raised, Flat, Hotspot and image buttons, each in normal, hover and pressed states.
- **Done when**: golden-image tests pass. Each test screen is rendered and compared with a stored PNG within a small tolerance. The test screens cover every item kind and fill kind. A changed picture needs an explicit "accept new golden" step.

### 1.3 `retroview`: the viewer

**Status: done 2026-12-13.** The starter board clicks through end to end (tested by `the_starter_board_clicks_through_from_login_to_logoff` and by hand); the viewer stands in for the built-in login handlers. `retroview <folder> [start]` or `retroview path/to/x.screen`. Draws the screen at any window size; hover, press, hand and text pointers, tooltips; buttons and the screen's menus run `Goto`, `Back`, `Forward`, `Home`, `If`, `Message`, `Confirm`, flags, `Select` and `SetText` locally, and list everything else as notes. Fields take typing (Tab moves on); tick boxes and choices work. Side panel: checker problems, placeholders, mouse position in canvas units, condition ticks, links (missing ones in red), timers with "Run now", a transition preview. Polls the folder every 0.5 s and reloads on save. All 41 transitions (`crates/retroview/src/transition.rs`). Keys: the screen's hot keys, Alt+Left/Right/Home, Ctrl+R, Esc leaves a field. Dependencies are built with `opt-level = 2` in debug builds, or drawing is too slow to use.

- `retroview <screen dir> [start screen]`: an eframe window that shows the rendered screen and re-renders on resize.
- Hover and press looks; clicking a button runs `Goto`, `Back`, `Home` locally and shows other actions as a note in a side panel ("would open forums: General").
- Side panel: the screen's conditions with a true/false tick box each (re-renders on change), placeholders shown as their names, the mouse position in canvas units, and the list of screens linked from this one.
- Watches the screen directory and reloads on save; shows load errors in the window.
- Plays transitions between screens (the 41 wipes can come one by one; Fade and None first).
- **Done when**: the starter-board drafts can be clicked through end to end in `retroview`.

### 1.4 Fonts and the starter screens

**Status: done 2026-12-13.** Fonts: Cinzel, Great Vibes, Noto Sans Math, Noto Sans Symbols 2 and Noto Sans Symbols added (`assets/fonts/README.md`). Screens: all 15 plus `totp_setup` and a shared footer, in `starter/screens/` (`starter/README.md`). A test checks that every required screen exists, loads, checks clean and links only to screens that exist. Spec gaps found while drafting: `ISSUES.md` #15 to #17.

- Collect the font files of D-26 with their licenses into `assets/fonts/`.
- Draft the starter board's screens (`login`, `newuser`, `totp`, `change_password`, `welcome`, `main`, `files`, `forums`, `mail`, `chat`, `whoison`, `logoff`, `out_of_time`, `missing`, `error`) as `.screen` files, in a deliberately retro style at 1920 × 1080.
