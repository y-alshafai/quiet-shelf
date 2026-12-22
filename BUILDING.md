# Build Quiet Shelf

You need an ARM64 Windows 11 PC, Rust and LLVM-MinGW:

```powershell
winget install Rustlang.Rustup MartinStorsjo.LLVM-MinGW.UCRT
```

Then, in this folder:

```powershell
.\build.ps1 test
.\build.ps1 build --release
.\build.ps1 package
```

`package` writes the ZIP and its SHA-256 to `dist`. Other build output goes to `%USERPROFILE%\.cargo\target-quiet-shelf`, or to `CARGO_TARGET_DIR` if you set it.

`--show` opens the shelf at once. `--preview` opens a test shelf with standard Windows apps, which opens nothing and leaves the tray, the startup entry and the saved pins alone.

## Code

| File | Job |
|---|---|
| `src/main.rs` | Window, tray icon, hovering, placing |
| `src/ui.rs` | Pages, lists, keyboard, mouse, animation |
| `src/model.rs` | Pins, settings and their file format, without Windows |
| `src/shell.rs` | Installed apps, icons, opening apps, reading and saving the settings file |
| `src/system.rs` | Theme, contrast and motion of Windows, start with Windows |
| `src/gfx.rs`, `src/glass.rs` | Drawing, and the liquid glass effect |
| `src/strings.rs` | French and Arabic |
| `src/access.rs` | Screen reader announcements |

`assets/make.mjs` rebuilds the icon from `assets/icon.svg`.
