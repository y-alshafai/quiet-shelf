# Building Quiet Shelf

The Windows app is written in Rust. It uses Win32 for the tray, windows and drawing, and the Windows Shell for app discovery and launching. The scripts under `installer/` build and verify the Windows Installer package.

## Docker

Use Docker in Linux container mode. The build runs the shared Rust tests and cross-compiles Windows ARM64, x64, and x86 with LLVM-MinGW. It checks each executable’s architecture, GUI subsystem, ASLR, DEP, and imports.

```sh
docker build --output type=local,dest=build .
```

`cargo test --locked --lib` exercises the shared settings, launch-target rules, layout, and palette code. This suite can run on Linux ARM64. The tray, Explorer integration, and installers require a Windows 11 desktop for functional testing.

## Windows installers

Run the following on Windows 11 with Python. Use `ARM64`, `x64`, or `x86` for `ARCH`.

```powershell
python installer/build_msi.py --arch ARCH --exe build/ARCH/QuietShelf.exe --notices build --output Quiet-Shelf-ARCH.msi --work build/msi-work
```

Setup installs per user. Desktop and Windows sign-in shortcuts are optional. Setup manages the Startup shortcut for the installed app.

## Desktop test

Close Quiet Shelf and run the test from an interactive Windows 11 desktop. The final path must be a fresh scratch directory. Pillow enables screenshot and color checks.

```powershell
python tests/desktop_smoke.py build/ARM64/QuietShelf.exe build/smoke-arm64
```

Use `--quick` for the x64 and x86 launch checks. Set `QUIET_SHELF_TEST_SHELL_MESSAGES=1` to replay the tray callback when Explorer ignores simulated mouse input.
