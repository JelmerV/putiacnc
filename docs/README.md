# Docs

| Path | What | For |
|---|---|---|
| [`features.md`](features.md) | Every feature and option of the program | users |
| [`posts/authoring.md`](posts/authoring.md) | Writing a post package: the manifest keys, templates, `--check-post` | post authors |
| [`testing.md`](testing.md) | The tests, the golden files, screenshots with `scripts/shot.sh` | contributors |
| [`translating.md`](translating.md) | Adding or fixing a language | translators |
| [`post-processor-spec.md`](post-processor-spec.md) | The design of the post-processor plugin system (the current work) | contributors |
| [`i18n-plan.md`](i18n-plan.md) | The plan for the translated interface | contributors |
| [`devlog/`](devlog/README.md) | What each phase of a piece of work did, found and left for the next one | contributors |
| [`site/`](site/) | The project web page: `index.html`, `gallery.html` and everything they load, published as is by `.github/workflows/pages.yml` | the web |
| [`images/`](images/) | Pictures used outside the web page: the app-store screenshot, the pictures in `features.md` | store, `features.md` |
| [`screenshot-projects/`](screenshot-projects/) | The example sign that `.github/workflows/screenshots.yml` photographs for the README and the web page | maintainers |

The README and the app-store listing (`packaging/*.metainfo.xml`) also show pictures from `site/` (the banners, the 2D and
3D screenshots, the demo video), so replacing one there changes all three places.
