# Quiet Shelf

Quiet Shelf is a lightweight Windows 11 tray launcher written in Rust. Hover over the tray icon to see your pinned apps, then click an icon to open it. The launcher waits for Windows messages while idle to minimize CPU use.

Your pinned apps and preferences stay on your PC. Quiet Shelf requires no account and includes no telemetry, analytics, or tracking.

Under **Appearance**, choose Stone Gray or Night Sky from the PhD portal. Each palette has Light and Dark modes and can follow the Windows setting. The 0.2.0 upgrade preserves your pins, language, and hover preferences.

<p>
  <img src="screenshots/app-grid.png" alt="Quiet Shelf pinned app grid in Stone Gray light" width="310" align="top">
  <img src="screenshots/night-sky.png" alt="Quiet Shelf pinned app grid in Night Sky dark" width="310" align="top">
</p>

## Download

[Download Quiet Shelf for Windows 11](https://github.com/y-alshafai/quiet-shelf/releases/latest). Choose ARM64 or x64 using **Settings > System > About > System type**. An x86 build is also available for compatibility on supported 64-bit Windows 11 systems.

Open the MSI to install for your account. For the portable edition, extract the ZIP and open `QuietShelf.exe`. The packages are unsigned and come with SHA-256 checksums.

## Use Quiet Shelf

- Right-click the tray icon and choose **Manage apps** to pin up to 32 favorites.
- Choose English, French, or Arabic under **Language**.
- Enable **Start with Windows** in Setup if you want the installed copy to open when you sign in.

Keep `QuietShelf.settings` private because it can contain paths to your apps.

## Build and contribute

See the [build and test instructions](BUILD.md). To [report a bug or suggest a change](https://github.com/y-alshafai/quiet-shelf/issues), include your Quiet Shelf version, Windows version, architecture, and steps to reproduce. Remove personal paths and account names from attachments.

Built by [Yamen Alshafai](https://github.com/y-alshafai).
