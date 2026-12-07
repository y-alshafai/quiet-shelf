# Building and testing Quiet Shelf

## Build the executable

From this directory, run the following with Docker in Linux container mode.

    docker build --output type=local,dest=build .

The image runs the state and path-validation tests with address and
undefined-behavior sanitizers, then cross-compiles ARM64, x64, and x86.
It checks each PE machine type, GUI subsystem, ASLR, DEP, and imports.
Windows 11 desktop behavior is tested separately on Windows.

## Build the MSI packages

Run the following on Windows 11 with Python. Use one of ARM64, x64, or x86
for ARCH.

    python installer/build_msi.py --arch ARCH --exe build/ARCH/QuietShelf.exe --notices build --output Quiet-Shelf-ARCH.msi --work build/msi-work

The installer uses Windows Installer APIs and the offline Quiet Switch
wizard artwork. It installs per user, offers optional desktop and Windows
Startup shortcuts, and opens the app or About only when selected on the
finish page. Setup manages startup independently of the portable app.
The builder validates the embedded cabinet against the source payload.

## Desktop smoke test

Run this on an interactive Windows 11 desktop with Quiet Shelf closed
and a fresh scratch directory.

    python tests/desktop_smoke.py build/ARM64/QuietShelf.exe build/smoke

The test exercises hover and right-click, glass corner rendering when
Pillow is installed, app management, scroll input, and launching. Set
QUIET_SHELF_TEST_SHELL_MESSAGES=1 to replay a tray message if Explorer
ignores simulated input.
