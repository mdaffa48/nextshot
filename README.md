<p align="center"><img src="assets/nextshot.png" alt="nextshot camera icon" width="80"></p>

# nextshot

A small Windows screenshot utility written in Rust. Press **Print Screen**, drag to select a region, annotate it, then copy the image or save a PNG. Captures stay on your computer.

[Download the x64 preview installer](https://raw.githubusercontent.com/mdaffa48/nextshot/1728e6038958196a548bb4723903ea66704462f4/v0.1.0/nextshot-setup.exe) · [Release notes and checksums](https://github.com/mdaffa48/nextshot/releases/tag/v0.1.0)

![The running nextshot editor with a selected region, arrow, text and rectangle](assets/preview.png)

*Native editor running under Wine over a simulated Windows desktop.*

## Install

Run `nextshot-setup.exe` on 64-bit Windows 10 or 11. This preview is unsigned. The installer uses your local Programs folder and adds a Start menu shortcut. No administrator privileges are required.

- **Start at sign-in** runs nextshot in the notification area when you log in. Right-click the tray icon to change this later.
- **Use Print Screen** turns off Windows' Print Screen shortcut for Snipping Tool for your account. If you leave this unchecked, nextshot uses **Ctrl+Shift+4**. **Win+Shift+S** stays available.
- If Snipping Tool still opens, sign out and back in. Check **Settings → Accessibility → Keyboard** on Windows 11. Other screenshot apps can also reserve the key.
- Uninstall from **Settings → Apps**. Setup removes the login entry and restores the previous Print Screen preference if it still has the value set by setup.

Both options are checked by default. You can also run the standalone [`nextshot.exe`](https://raw.githubusercontent.com/mdaffa48/nextshot/1728e6038958196a548bb4723903ea66704462f4/v0.1.0/nextshot.exe). The standalone build leaves Windows' Print Screen preference unchanged.

## Capture and edit

Click the tray icon or use the global shortcut. Right-click the icon to choose Print Screen, Ctrl+Shift+4, Ctrl+Shift+X, Ctrl+Alt+S, or F8. If the chosen shortcut is unavailable, nextshot tries an alternative and reports the conflict.

| Key | Action |
| --- | --- |
| V | Move the topmost annotation under the pointer. Drag empty space to move the entire selection with its annotations. |
| P / A | Freehand pen / arrow |
| R / F | Outline / filled rectangle. The inside of an outline counts as empty space. |
| T | Add text or click a label to edit it. Enter commits, Shift+Enter adds a line, Esc cancels the edit. |
| Arrow keys | Nudge a selected annotation by one pixel. Hold Shift for ten pixels. |
| Delete | Remove the selected annotation |
| Ctrl+Z / Ctrl+Y | Undo / redo |
| Ctrl+C or Enter | Copy the annotated image to the clipboard |
| Ctrl+S | Save a PNG |
| Esc | Cancel the current edit or drag, clear a selection, or close the capture |

Use the color circle and size control to change color, stroke width or text size. Only the cropped desktop and annotations appear in the exported image. In a text field, standard editing shortcuts take precedence.

## Design and resource use

The app uses Win32 through `windows-sys`, GDI for painting and the Windows GDI+ PNG encoder. A blocking message loop waits for a registered shortcut or tray interaction. There is no polling, browser runtime, background screen recording or upload service.

A capture allocates two bitmaps across the virtual desktop. At 32 bits per pixel these require about 16 MiB at 1080p or 63 MiB at 4K, plus the selected region during export. The editor drops both surfaces on close. Undo stores changes to annotations and selection geometry. Actual working set varies with Windows, display configuration and clipboard ownership.

This preview was cross-compiled and exercised under Wine. Native Windows startup, Snipping Tool priority, mixed-DPI monitors and memory usage need testing on Windows hardware.

## Build

Use Rust stable, an x64 Windows toolchain and NSIS 3.11 with the amd64 Unicode target. With MSVC, run from a Developer PowerShell with the Windows SDK resource compiler and `makensis` on PATH.

```powershell
cargo test --locked
cargo build --release --locked
New-Item -ItemType Directory -Force dist
Copy-Item target/release/nextshot.exe dist/
makensis installer.nsi
```

On Linux with MinGW-w64, NSIS and rustup installed, use the following commands.

```sh
rustup target add x86_64-pc-windows-gnu
cargo test --locked
cargo build --locked --release --target x86_64-pc-windows-gnu
mkdir -p dist
cp target/x86_64-pc-windows-gnu/release/nextshot.exe dist/
makensis installer.nsi
```

Run `nextshot.exe --capture` to open the editor immediately. Run `nextshot.exe --quit` to close a running instance.
