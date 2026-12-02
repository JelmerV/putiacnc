# Flatpak

A Flatpak is a Linux package that runs the program inside a sandbox: the app sees its own
copy of the libraries it was built with, plus only the parts of the system it was given
permission to see. PutiaCNC's Flatpak manifest is `packaging/io.github.jelmerv.putiacnc.yml`.

**It has not been built or run with `flatpak-builder` yet, and it is not on Flathub yet.**
It was written on a machine that has no `flatpak-builder`, so it is unvalidated: the steps
below are what a maintainer has to run, not a description of a working package.

## Installing it (once it is on Flathub)

    flatpak install flathub io.github.jelmerv.putiacnc
    flatpak run io.github.jelmerv.putiacnc

`flatpak update` updates it with the rest of the Flatpaks.

## What the sandbox means for your files

PutiaCNC reads and writes **your own** files: the projects you open and save, and its own
libraries under `~/.config/putiacnc` (machines, tool libraries, preferences). Because of that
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

The runtime is `org.freedesktop.Platform` 24.08; it supplies X11, Wayland, XKBcommon, OpenGL
and fontconfig, which is what the windowing and font code in the app needs. OpenSSL, which
`ureq`/`native-tls` needs to reach GitHub, comes from the `org.freedesktop.Sdk.openSSL`
sdk-extension.

## Building it by hand (maintainers)

    flatpak-builder --user --install --force-clean build-dir packaging/io.github.jelmerv.putiacnc.yml

That builds the current `main` (the repository has no tags yet; once a release is tagged,
change `branch: main` to `tag: v<version>` in the manifest) and installs the result as the
user's copy of `io.github.jelmerv.putiacnc`. The build uses the network to fetch the crates.
To run the built tree without installing it:

    flatpak-builder --run build-dir /app/bin/putiacnc

Flathub requires vendored sources, so before the manifest can be submitted a
`cargo-sources.json` must be generated with `flatpak-cargo-generator` and added as a source,
with `offline: true` restored and `--offline` passed to cargo. That file is not in this
repository yet; without it the build uses the network.

`flatpak-builder-lint manifest packaging/io.github.jelmerv.putiacnc.yml` and
`flatpak-builder-lint repo <repo>` are the checks Flathub runs on submission: they look at the
manifest's keys, the app id, the finish-args and the AppStream metadata, and the repo for
unwanted files.

Submitting to Flathub is a separate step, done by the maintainer: it means a pull request to
<https://github.com/flathub/io.github.jelmerv.putiacnc> with this manifest, after it has been
built and run here.
