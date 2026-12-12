# Phase 4: packaging, CI workflows and docs

[Index](README.md) · previous: [Phase 3](phase-3-gcode-headers-and-ui-text.md) · next: [Phase 5](phase-5-visual-branding.md)

The installers, the release and Flatpak workflows, the CI helper scripts, the issue templates, the licence notices, the README
and the docs now name PatioCNC. The release files are `patiocnc-<v>-x86_64.AppImage`, `PatioCNC-<v>-macos.dmg`,
`PatioCNC-<v>-windows-x86_64.zip` and `.msi`; the app id is `io.github.jelmerv.patiocnc` everywhere. No code or golden file
changed in this commit (`0ca7b06`; `git diff --stat 76c162f 0ca7b06 -- src gui/src tests` is empty).

## What moved where

- `packaging/` (`git mv`): `io.github.jelmerv.patiocnc.{desktop,metainfo.xml,yml}`, `patiocnc-project.xml`,
  `windows/patiocnc.wxs`.
  - Desktop file: `Name=PatioCNC`, `Exec=patiocnc %f`, `Icon`/`StartupWMClass` = the app id,
    `MimeType=application/x-patiocnc-project;application/x-putiacnc-project;` (the old type listed, not defined: D2).
  - MIME: `application/x-patiocnc-project`, glob `*.patio`.
  - macOS (`build-dmg.sh`): `PatioCNC.app`, bundle id and UTI `io.github.jelmerv.patiocnc[.project]` for `.patio`, plus a
    second document type, role Viewer, for `.putia` and `.putiacnc`.
  - WiX: names, `Software\PatioCNC`, `ARPHELPLINK`, `PatioCNC.exe`, a **new `UpgradeCode`** (`718333F1-…`). PatioCNC is a new
    product line, so its installer neither upgrades nor removes an installed PutiaCNC.
  - AppImage: `patiocnc.AppDir`, zsync `gh-releases-zsync|JelmerV|patiocnc|latest|patiocnc-*x86_64.AppImage.zsync`.
  - `install.sh`, `build-msi.sh`, `windows/license.rtf`, `gui/build.rs` (`ProductName`, `FileDescription`).
- `.github/`: `release.yml` (file names, metainfo and desktop checks), `flatpak.yml`, `ci/smoke-msi.ps1`,
  `ci/smoke-flatpak.sh`, `ci/capture-sign.sh`, `ci/test_ci_scripts.py`, the three issue templates.
- `about.hbs` and `THIRD-PARTY-LICENSES.txt` headers (edited by hand to match; `cargo-about` is not installed here); package
  descriptions in both `Cargo.toml`s.
- Docs: `README.md` (it now says how PutiaCNC projects open and that the setup is imported on first start), `AGENTS.md`,
  `ARCHITECTURE.md`, `TODO.md`, `docs/*.md`, `docs/site/{index,gallery}.html` and `sitemap.xml`
  (`jelmerv.github.io/patiocnc`), the examples' READMEs, `libraries/gen_bit_libraries.py`.
- `CHANGELOG.md`: an `[Unreleased]` entry for the rename and the PutiaCNC import; the header says the fork was called PutiaCNC
  up to 0.8.0. Released sections untouched.

## Decisions / deviations from the spec

- **Kept as they are**, on purpose: the upstream credit (`tonyrh/putiacnc` in the README, metainfo, CHANGELOG and
  `libraries/machines.json` sources); the GoatCounter account `putiacnc.goatcounter.com` in the parked site page (an outside
  account, renamed only if the maintainer wants to); the AGENTS.md paragraph on PutiaCNC names.
- **Phase 5 material left alone**: the icon paths `assets/putiacnc.ico` and `assets/icons/putiacnc-*.png` (the files are renamed
  with the new artwork), and the engraved "PutiaCNC" in `docs/screenshot-projects/`, `docs/site/gallery/`,
  `examples/projects/oval-sign.project.json`, `examples/*.rs` and `src/sample.rs`, which phase 5 changes together with the
  screenshots that show it. Inside the dmg the generated `.icns` and `.iconset` already have the new name.
- **AGENTS.md's cloud setup line** reads `if [ -d patiocnc ]`, the checkout folder after the repo rename (phase 6). Until then a
  fresh clone is still called `putiacnc`, so the environment's setup script keeps the old folder name until phase 6.
- **`install.sh --uninstall`** removes every file it installed; the empty caches that `update-mime-database`,
  `update-desktop-database` and `gtk-update-icon-cache` rebuild stay in the prefix, as before. The spec's "leaves the prefix
  empty" was stricter than the script ever was.
- `docs/devlog/rebrand-patiocnc/spec.md`'s background table linked two packaging files by their old names; the links now point
  at the renamed files (the old names stay as text).

## Gate: what was run

- `desktop-file-validate packaging/io.github.jelmerv.patiocnc.desktop`: exit 0, no output.
- `appstreamcli validate --no-net packaging/io.github.jelmerv.patiocnc.metainfo.xml`: exit 0 ("Validation was successful",
  one info: `developer-info-missing`, as before the rename).
- The dmg's `Info.plist` heredoc and the WiX file parse with `xmllint`; `sh -n` on every `packaging/*.sh`.
- `install.sh` into a temporary `PREFIX` (with a stand-in binary in a temporary `CARGO_TARGET_DIR`, to skip the release
  build): it installed the program, the desktop file, the MIME package and eight icons. `--uninstall` removed all of them, and
  the rebuilt `globs2` and `mimeinfo.cache` were empty.
- `python3 .github/ci/test_ci_scripts.py`: 14 tests OK. `cargo test --test integration docs_links::`: 2/2.
- The full gate for phases 1–4 on the PR's final commit is in the PR description.

## Open problems

- The release, Flatpak and MSI workflows run only on tags or on manual dispatch, so the renamed artifacts are first built in
  phase 6's dry run.

## Traps for the next phase

- Phase 5 renames the icon files: change `gui/build.rs` (`set_icon` and `rerun-if-changed`), `gui/src/main.rs`,
  `gui/src/about.rs`, `build-appimage.sh`, `build-dmg.sh`, `build-msi.sh`, `install.sh` and the Flatpak manifest in the same
  commit.
- Changing the engraved sample text changes geometry: regenerate the goldens it affects in a commit of its own and give the
  reason for each changed snapshot.
