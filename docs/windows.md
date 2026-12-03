# Installing PutiaCNC on Windows

## What you get

The releases page carries two files for Windows:

| File | What it is |
|---|---|
| `PutiaCNC-<version>-windows-x86_64.msi` | the installer: adds PutiaCNC to the Start menu, lists it in *Apps & features* (where it can be removed again), and installs the icon, README, licence and third-party notices next to `PutiaCNC.exe` |
| `PutiaCNC-<version>-windows-x86_64.zip` | the portable form, for a USB stick or a folder you keep yourself: unzip it and run `PutiaCNC.exe`. Nothing is installed and nothing is registered |

Both hold the same programme. The installer puts it in `C:\Program Files\PutiaCNC` for every account on the computer
(the setup asks where, and can be pointed at another folder). It needs no other runtime and no administrator beyond the
usual "do you want to allow this app to make changes" prompt.

## How to install

1. Download `PutiaCNC-<version>-windows-x86_64.msi` from the [releases page](https://github.com/JelmerV/putiacnc/releases).
2. Double-click it. Accept the licence, choose the folder, click *Install*.
3. PutiaCNC appears in the Start menu. Nothing else is added: no desktop shortcut, no `PATH` entry, no background service.

To remove it, use *Settings → Apps → Installed apps → PutiaCNC → Uninstall*, or *Apps & features* on Windows 10. The
uninstaller removes the programme and the Start-menu entry; project files, tool libraries and settings you made in the app
stay where they are, and a later install finds them again.

## The installer is not signed

The `.msi` is built unsigned: the project does not have a code-signing certificate. Windows SmartScreen will therefore
warn the first time the file is opened ("Windows protected your PC"). That is expected for this installer. Choose *More
info*, check that the file came from this repository's releases page, and then *Run anyway*.

Unsigned means two things in practice: SmartScreen shows the warning, and the publisher name in the prompt is not
verified. It does not mean the file was altered. If you would rather not run an installer at all, the portable zip is the
same programme without the Start-menu entry and the uninstaller.

## How the installer is built

`packaging/windows/putiacnc.wxs` is the installer definition, in the WiX Toolset v3 dialect, and `packaging/build-msi.sh`
builds it. The release workflow's `windows-msi` job (in `.github/workflows/release.yml`, on `windows-latest`) runs that
script after `cargo build --release -p putiacnc-gui` and attaches the result to the same draft release as the zip.

- **WiX v3** (`candle.exe` and `light.exe`), not v4/v5 and not NSIS. The `windows-latest` image carries WiX Toolset
  3.14.1.8722, and the workflow pins the Chocolatey package `wixtoolset` at 3.14.1 so the build does not depend on the
  image, which keeps it reproducible and needs no paid service. v4/v5 arrive through `dotnet tool install --global wix`,
  which needs the .NET SDK tool path set up and a move to a different source dialect for no gain here; NSIS is a fine
  tool but makes an `.exe`, not an `.msi`.
- WiX v3 has no `wix build` command; that is v4. The script therefore runs `candle` (compile) and then `light` (link),
  which is how a v3 build works.
- The version comes from `gui/Cargo.toml`, the same place the zip and the other builds read it.
- The `UpgradeCode` in the `.wxs` must never change: it is how a newer installer recognises and replaces an older one.

## Not yet run on Windows

The installer has not been built or installed on a Windows machine yet. It is written and its WiX source is checked
against the WiX v3 schema, but the first real `.msi` will come out of the release workflow, and installing it has not been
tried. Treat the first release that carries the `.msi` as a test of it, and report what the setup does.
