# Docs

| Path | What | For |
|---|---|---|
| [`features.md`](features.md) | Every feature and option of the program | users |
| [`windows.md`](windows.md) | The Windows installer: what it installs, how to remove it, that it is unsigned, how it is built | Windows users, maintainers |
| [`controllers.md`](controllers.md) | What Smoothieware and Duet / RepRapFirmware expect, the gaps against the post manifest, and future golden cases; a research page, nothing run on hardware | post authors |
| [`posts/authoring.md`](posts/authoring.md) | Writing a post package: the manifest keys, templates, `--check-post` | post authors |
| [`testing.md`](testing.md) | The tests, the golden files, screenshots with `scripts/shot.sh` | contributors |
| [`engineering/rust-standards.md`](engineering/rust-standards.md) | Rust engineering standards: formatting, visibility, error handling, safety, dependencies | contributors |
| [`engineering/testing-and-performance.md`](engineering/testing-and-performance.md) | Verification gates, golden immutability, reproducible benchmarks, PR evidence checklist | contributors |
| [`translating.md`](translating.md) | Adding or fixing a language | translators |
| [`flatpak.md`](flatpak.md) | The Flatpak: what it contains, the sandbox, how to build it by hand | users, maintainers |
| [`arm64.md`](arm64.md) | Running on a 64-bit Raspberry Pi: what was tried, what is unknown, the options for shipping an ARM64 build | contributors, maintainers |
| [`macos-notarization.md`](macos-notarization.md) | How the macOS dmg would be signed with a Developer ID and notarized, what that costs, and the ad-hoc fallback | maintainers |
| [`devlog/`](devlog/README.md) | One folder per sprint: its spec, what each phase did, found and left for the next one, and the prompts; the index lists the sprints with their dates and status | contributors |
| [`devlog/post-processors-and-machines/`](devlog/post-processors-and-machines/README.md) | Pluggable post-processors and machines (done, shipped in v0.8.0): [`spec.md`](devlog/post-processors-and-machines/spec.md), the phase logs | contributors |
| [`devlog/i18n/`](devlog/i18n/README.md) | The translated interface (v0.7.0): [`plan.md`](devlog/i18n/plan.md) | contributors |
| [`devlog/TEMPLATE/`](devlog/TEMPLATE/README.md) | Copied to start a new sprint: the sprint page, the spec's headings, a phase file, `prompts/` | contributors |
| [`site/`](site/) | The project web page: `index.html`, `gallery.html` and everything they load, published as is by `.github/workflows/pages.yml` | the web |
| [`images/`](images/) | Pictures used outside the web page: the app-store screenshot, the pictures in `features.md` | store, `features.md` |
| [`screenshot-projects/`](screenshot-projects/) | The example sign that `.github/workflows/screenshots.yml` photographs for the README and the web page | maintainers |

The README and the app-store listing (`packaging/*.metainfo.xml`) also show pictures from `site/` (the banners, the 2D and
3D screenshots, the demo video), so replacing one there changes all three places.

Every relative link in the repository's `.md` and `.html` files is checked by `tests/docs_links.rs` (part of
`cargo test`): moving a file without updating the links to it fails the tests.
