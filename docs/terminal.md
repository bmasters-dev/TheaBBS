# TheaBBS terminal, `thea-term` (draft)

Status: draft, 2026-12-13. Decisions marked **D-nn** are listed in `DECISIONS.md`. Decided already: a dedicated graphical desktop program, not a browser.

## 1. What the member sees

```
┌─ Castle BBS ─ thea-term ───────────────────────────┐   ┌─ Forums: General ── Castle BBS ─┐
│ Terminal  Go  [board menus from the screen…]  Help │   │ topics      │ messages          │
├────────────────────────────────────────────────────┤   │             │                   │
│                                                    │   └─────────────────────────────────┘
│       main screen (1920 × 1080 canvas, scaled)     │   ┌─ Chat: Lobby ── Castle BBS ─────┐
│                                                    │   │ <Ann> evening all               │
├────────────────────────────────────────────────────┤   └─────────────────────────────────┘
│ Conn 2 │ On 0:14 │ Left 45 min │ ↓ 63% │ ✉ 1 │21:37│     ← slot windows are separate
└────────────────────────────────────────────────────┘       desktop windows
```

- **One main window** with a menu bar, the screen, and a status bar (connection, time on, time left, transfers, new mail, clock).
- **Slot windows** (forums, libraries, mail, chat, who's-online, search, about you, documents, add-ons, transfers) are **separate desktop windows** (**D-28**, decided): they can go on a second monitor, show up in the taskbar, and behave like any other window on the member's desktop. Their titles carry the board's name, so windows from two boards are never confused.
- They are ordinary GTK4 windows (**D-65**). Closing the main window, or disconnecting, closes the board's slot windows.
- The terminal remembers each window's size, and its position where the desktop allows it: Windows and X11 do, while Wayland lets only the desktop place windows.
- A **Window** menu lists the open slot windows and can bring them all to the front.
- The **Terminal** menu belongs to the program: connect, disconnect, board list, settings, full screen. **Window** lists the slot windows. **Go** is built in: Back, Forward, Home, Bookmark this screen, Bookmarks (the sidebar, D-118). The other menus come from the current screen.
- Keyboard: button hot keys, Tab and arrow keys move between buttons, Enter presses. Esc and Alt+Left go back, Alt+Right forward, Alt+Home home, F11 full screen (no menu bar or status bar); these keys belong to the terminal and cannot be button keys (`screen-format.md` §7.1). While a field has the keyboard, letters go into it, so hot keys wait: Esc lets go of the field (a second Esc goes back), and Tab moves on to the next button or field.

## 2. Board list

The program opens on a **board list**, like a dialing directory: name, address (`host:port`), notes, last visit, a stored sign-in token if the member chose "remember me", and the board's pinned server key (only for boards without a normal certificate, `protocol.md` §2). Adding a board takes an address. Boards can be exported and imported as a small file to share, with name and address only: sign-in tokens and pinned keys are never exported.

## 3. Rendering screens

- Screens are drawn by the `thea-render` crate: a CPU vector renderer (**tiny-skia**) for shapes, fills and patterns, **cosmic-text** for text layout (shaping, wrapping, many scripts). Glyphs are drawn as outlines through tiny-skia, which also usernames rotated text, since cosmic-text's own glyph images are axis-aligned. cosmic-text is set up to use **only** the bundled fonts and board fonts, never the fonts installed on the member's machine, so every member sees the same picture, and the `image` crate for pictures (**D-25**). The outline path is proven by `prototypes/render/`: cosmic-text's `SwashCache::get_outline_commands` gives y-up outlines in pixels, which are flipped and moved into one tiny-skia `Path` per text item, so rotation, gradients, shadows and clipping treat text like any other shape.
- The screen is rendered to an image at the window's real pixel size, so it is sharp on any display, and re-rendered on resize. Screens are static between changes, so a CPU renderer is fast enough, and it gives the same picture on every machine.
- **Transitions** (the wipes) blend the old and new images on the GPU.
- **Buttons**: hover and pressed looks are drawn locally, with no round trip. Raised buttons have a 3-D look.
- **Patterns**: the 30 two-color and 16-color classic fill patterns are built into the renderer.

## 4. Program stack

- **GTK4** (the `gtk4` crate) for the program's own interface: board list, menus, slot windows, forms, the status bar (**D-65**, replacing egui from **D-24**), like the admin's other programs. The screen itself is still drawn by `thea-render` into a GTK drawing area (`thea-canvas`).
- **GStreamer** plays videos in the Files viewer (an app sink hands RGBA frames to the window).
- **Tokio** with `tokio-rustls` for the connection, on a background thread.
- **GStreamer** also plays screens' sounds (Ogg Vorbis, WAV, MP3, FLAC) from memory (#121).
- The screen renderer is a separate crate, so the user interface could move to another toolkit later without touching screen drawing.

Alternatives considered (D-24): iced (cleaner architecture, more work for custom drawing and floating windows); Slint (polished, declarative, less suited to free-form MDI windows); fully custom on winit + wgpu (total control of the look, by far the most work).

## 5. Fonts

The terminal ships a fixed font set, so every member sees the same screen (**D-26**):

| Logical face | Font (SIL Open Font License) | Why |
|---|---|---|
| `serif` | Liberation Serif | Same letter widths as Times New Roman |
| `sans` | Liberation Sans | Same letter widths as Arial |
| `mono` | Liberation Mono | Same letter widths as Courier New |
| `symbol` | Noto Sans Math | Greek letters and math signs |
| `dingbats` | Noto Sans Symbols 2, with Noto Sans Symbols for what it lacks | Pictures and symbols |
| `script` | Great Vibes | A formal script face for headings and signatures |
| `logotype` | Cinzel (Roman capitals, variable weight) | A display face for titles and logos |

Bundled in `assets/fonts/` (step 1.4); `assets/fonts/README.md` lists sources and licenses.

Because the Liberation fonts have the same metrics as the common Windows fonts, text designed with those fonts wraps in the same places. Boards can add fonts; the terminal fetches them like any other asset.

## 6. Local data

- Per board: cached assets and persistent screens (by content hash, size-capped, least-recently-used eviction), partial downloads for resume, the sign-in token. Bookmarks live on the server.
- Downloads go to a folder the member chooses, by default `~/Downloads/TheaBBS/<board>/`.
- Nothing the board sends is ever run. Downloaded files are just files.

## 7. Platforms and distribution

- **Linux and Windows** both first-class (**D-27**): Linux (Debian) now; Windows unscheduled, whenever the user gets to it (decided 2026-12-14). Nothing is built that would keep it from Windows later.
- **Testing Windows**: the Windows build is cross-compiled on Debian (Rust target `x86_64-pc-windows-gnu` with the `mingw-w64` package) and tested in a **VirtualBox** Windows 11 guest (VirtualBox 7.2 is installed here; Windows 11 needs its TPM 2.0 and Secure Boot settings turned on). A VirtualBox guest has weak 3D support, so the terminal must start with a software OpenGL fallback; that is a good test in itself, because members' old PCs will need it too.
- **macOS** is not tested. Rust programs need macOS 10.12 or newer, so the Snow Leopard (10.6) disc cannot run it, and Apple's license allows macOS virtual machines only on Apple hardware. The code stays portable, so a macOS build can be added whenever a Mac is available.
- Builds: a `.deb` for Debian and Ubuntu (D-82: the only Linux package; no AppImage or Flatpak), and for Windows, when its support comes, an installer.
- A board can offer the terminal downloads in a file library. The terminal does not update itself (**D-11**); it tells the member a newer version exists.

## 8. Admin mode

When the member holds admin powers (`accounts.md` §4.2), the terminal shows a **Admin** menu with the work done while on the board (D-64): who's online and what each slot is doing, disconnecting a member, the activity log, the upload and member approval queues, moderation, and broadcast. These are built-in windows fed by the protocol, not screens, each its own desktop window. Setting the board up (settings, areas, templates, accounts and the rest) is the configuration app's job, which works without a running board.

The menu lists only the windows the board says the member may open (`Powers`, `protocol.md` §6), and changes while connected if the admin's powers change:

- **Who's online (admin)**: one row per visit with connection, member, address, screen, open windows, minutes on and left; **Message…** sends a notice, **Disconnect…** asks for a reason first. The member's own line has neither.
- **Activity log**: newest first, filtered by kind, member and the last so many days; new rows appear at the top as they happen.
- **Waiting for approval**: members to **Approve** or **Turn away**, uploads to **Approve** or **Reject** with a reason, and reported profiles (picture, words and each report) with **Looks fine**, **Hide it**, **Remove the picture** and **Clear what they wrote**.
- **Broadcast**: a box and a Send button; everyone on gets it as a notice.
