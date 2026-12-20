# System Menu

![Made with AI](https://raw.githubusercontent.com/ajsem1337/ajsem1337/main/assets/made-with-ai.svg)
[![CI](https://img.shields.io/github/actions/workflow/status/ajsem1337/system-menu/tests.yml?branch=main&style=for-the-badge&logo=githubactions&logoColor=F2C9DC&label=CI&labelColor=161B22)](https://github.com/ajsem1337/system-menu/actions/workflows/tests.yml)

A Noctalia launcher for your package manager, system monitor and terminal,
with a native system-information panel.

## Install

```sh
noctalia msg plugins source add ajsem-system-menu git https://github.com/ajsem1337/system-menu.git
noctalia msg plugins enable ajsem1337/system-menu
```

Add `ajsem1337/system-menu:button` in bar settings, then choose your applications
in plugin settings. See [configuration and usage](system-menu/README.md).

## Development

```sh
cargo test
(cd system-menu && lua5.4 ../tests/test_ui.lua)
noctalia plugins lint system-menu
```

The helper in `system-menu/bin/` is built by CI in the pinned container from
[`ci/helper.Dockerfile`](ci/helper.Dockerfile). After changing `src/`, `Cargo.lock`
or that image, commit the `system-menu-helper-*` and `THIRD-PARTY-LICENSES`
artifacts from the Tests workflow; CI fails until the bundled files match.

MIT — [LICENSE](LICENSE). Inspired by [GNOME Logo Menu](https://github.com/Aryan20/Logomenu).

---

<p align="center"><sub>Built by <a href="https://github.com/ajsem1337">ajsem</a> with AI assistance.</sub></p>
