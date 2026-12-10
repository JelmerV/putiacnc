# Flatpak

A Flatpak is a Linux package that runs the program inside a sandbox: the app sees its own
copy of the libraries it was built with, plus only the parts of the system it was given
permission to see. PatioCNC's Flatpak manifest is `packaging/io.github.jelmerv.patiocnc.yml`.

The **Flatpak** GitHub Actions workflow builds the checked-out source, installs
the bundle, and checks for a PatioCNC window under Xvfb. The run uploads the
bundle, build and launch logs, and a screenshot.

## Installing it (once it is on Flathub)

    flatpak install flathub io.github.jelmerv.patiocnc
    flatpak run io.github.jelmerv.patiocnc

`flatpak update` updates it with the rest of the Flatpaks.

## What the sandbox means for your files

PatioCNC reads and writes **your own** files: the projects you open and save, and its own
libraries under `~/.config/patiocnc` (machines, tool libraries, preferences). Because of that
the manifest grants `--filesystem=home`, i.e. the app can read and write everything in your
home directory. That is the whole reason for the rule; without it you could not open a
project outside the sandbox.

What the Flatpak cannot do:

- it cannot see the rest of the system (the manifest grants nothing outside your home
  directory; `/usr`, `/etc` and other users' files are invisible),
- it has no access to hardware beyond what `--device=dri` gives (the GPU, for the 3D preview)
  and the display (`--socket=wayland`, `--socket=fallback-x11`),
- it has no D-Bus access apart from `org.freedesktop.Flatpak` (which is how the app opens a
  browser for "Help → Check for updates" and the About links). It talks to no other service.

The Freedesktop runtime is 25.08. The manifest uses its SDK and the
`org.freedesktop.Sdk.Extension.rust-stable` extension to build the app.

## Building it by hand (maintainers)

Install Flatpak and `flatpak-builder`, then run these commands from the repository root.

```sh
flatpak remote-add --user --if-not-exists flathub https://flathub.org/repo/flathub.flatpakrepo
flatpak install --user flathub org.freedesktop.Platform//25.08 org.freedesktop.Sdk//25.08 org.freedesktop.Sdk.Extension.rust-stable//25.08
flatpak-builder --user --install --force-clean build-dir packaging/io.github.jelmerv.patiocnc.yml
flatpak run io.github.jelmerv.patiocnc
```

The manifest uses this checkout. Flatpak Builder downloads the SDK and the
archives listed in `packaging/cargo-sources.json`. Cargo then builds offline
from those archives and the pinned versions in `Cargo.lock`.

Regenerate the source list whenever `Cargo.lock` changes. With `curl` and `uv`
installed, use the same generator revision used for the checked-in file.

```sh
generator=$(mktemp -d)
curl -fsSL https://raw.githubusercontent.com/flatpak/flatpak-builder-tools/9d86d336a39b9af38b86f114b6ce5820fe260f91/cargo/flatpak-cargo-generator.py -o "$generator/flatpak-cargo-generator.py"
uv run --script "$generator/flatpak-cargo-generator.py" Cargo.lock -o packaging/cargo-sources.json
```

Use `flatpak-builder-lint manifest packaging/io.github.jelmerv.patiocnc.yml`
and `flatpak-builder-lint repo <repo>` when preparing a Flathub submission.
Replace the local directory source with a source pinned to the release tag.

Submitting to Flathub is a separate step, done by the maintainer: it means a pull request to
<https://github.com/flathub/io.github.jelmerv.patiocnc> with this manifest, after it has been
built and run here.
