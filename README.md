# Quiet Shelf

Quiet Shelf keeps your favourite apps beside the clock: rest the pointer on its icon and choose one. It is written in Rust and made for Windows 11 on ARM: 100% native ARM64, with no emulation.

Everything stays on your PC. There is no account, telemetry or background service.

<p>
  <img src="docs/light.png" width="32%" alt="The shelf in the light theme: twelve apps in a grid">
  <img src="docs/apps.png" width="32%" alt="Manage apps: a searchable list of installed apps, with a tick on those already pinned">
  <img src="docs/dark.png" width="32%" alt="The shelf in the dark theme">
</p>

## Download

Download the ZIP from [Releases](https://github.com/y-alshafai/quiet-shelf/releases/latest), extract it to a folder you will keep and open `QuietShelf.exe`. It needs Windows 11 on an ARM PC and does not run on Intel or AMD PCs. The program is not signed, so Windows may ask you to confirm before it opens.

## Use

Rest the pointer on the icon by the clock, or click it, then choose an app. The icon may be behind the small arrow.

- **Manage apps.** The pencil opens a searchable list of your installed apps. Click one to pin it, and again to take it off. The Pinned tab changes the order. Browse adds a program or shortcut that is not in the list. The shelf holds up to 32 apps.
- **Settings.** Right-click the icon, or use the gear: start with Windows, light or dark theme, English, French or Arabic, and whether the shelf opens on a quick hover, a longer hover or only a click.

The shelf also works from the keyboard: arrows or Tab to move, Enter to choose, Esc to go back.

Your pins and settings are in one file, `QuietShelf.settings`, beside the program. Copy it to take them to another PC. If you used version 0.2, exit it first. Version 1.0 takes over the pins of an installed 0.2; for a portable copy, put its settings file beside the new program.

Quiet Shelf uses about 3 MB of memory after it starts, about 20 MB once the shelf has been used and closed, and no measurable CPU time while closed.

## Build and contribute

See [BUILDING.md](BUILDING.md). Report a fault in [Issues](https://github.com/y-alshafai/quiet-shelf/issues), without personal information.

## Licence

[MIT License](LICENSE). Components are listed in [ThirdPartyNotices.txt](ThirdPartyNotices.txt).

Built by [Yamen Alshafai](https://github.com/y-alshafai).
