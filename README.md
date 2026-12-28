# Stix

A tiny, fast screenshot tool for Windows that lives in the tray. One file of about 210 KB, about 3 MB of memory
at rest. Written in Rust with no dependencies.

Press Print Screen, drag an area, then copy, save, print, pin or search it.
Right-click the tray icon for Options. Right-click a selection for the same actions as the toolbar.

| Keys | Action |
|---|---|
| Enter | Select the whole screen, or copy the selection |
| Ctrl+C / S / P / T | Copy, save, print, pin to screen |
| P L A R M T | Pen, line, arrow, rectangle, marker, text |
| Mouse wheel | Thickness of the mark you are drawing, or the one under the pointer. Arrowheads and text grow too. The circle at the pointer is the exact size |
| Drag text | Move it, while typing or later. Click it to edit, Delete to remove it |
| Shift while drawing | Straight lines, squares |
| Arrow keys | Move the selection, or the text whose box is showing. Ctrl moves faster, Shift resizes |
| Ctrl+Z / Ctrl+Y | Undo, redo |
| Esc | Close |

Pinned pictures: drag to move, scroll to zoom, double-click or Esc to remove.

Settings are stored in `%APPDATA%\Stix\settings.ini`.

## Updates

Once a week Stix asks GitHub for the number of the newest release and tells you if it is higher than yours.
It sends nothing about you and never downloads anything itself. Options has a switch to turn this off and a
Check now button. Nothing else in Stix goes online on its own.

To publish an update, raise `version` in `Cargo.toml`, build, and attach `Stix.exe` to a GitHub release
tagged with the same number, such as `v0.4.0`.

## Build

You need Rust and the Visual Studio Build Tools with the Windows SDK.

    cargo build --release

The app is written to `target\release\stix.exe`.

If the linker reports that it can't open a file, the folder path is too long. Move the project
somewhere shorter or set `CARGO_TARGET_DIR` to a short path.

`cargo test` runs the tests. `cargo run --release --features dev -- --bench` prints timings.

Rust puts your home folder's path, including your Windows username, inside the finished app. Before
publishing a build, remove it in PowerShell with:

    $env:RUSTFLAGS = "--remap-path-prefix=$HOME=."
    cargo build --release
