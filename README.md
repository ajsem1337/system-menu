<p align="center">
  <img src="https://raw.githubusercontent.com/ajsem1337/ajsem1337/main/assets/projects/system-menu.svg" alt="System Menu" width="100%" />
</p>

![Made with AI](https://raw.githubusercontent.com/ajsem1337/ajsem1337/main/assets/made-with-ai.svg)
[![CI](https://img.shields.io/github/actions/workflow/status/ajsem1337/system-menu/tests.yml?branch=main&style=for-the-badge&logo=githubactions&logoColor=F2C9DC&label=CI&labelColor=161B22)](https://github.com/ajsem1337/system-menu/actions/workflows/tests.yml)

A [Noctalia](https://github.com/noctalia-dev/noctalia) bar menu that opens your package manager,
system monitor and terminal, and shows system information.

## Installation

Requires Linux on x86_64 or aarch64, Noctalia with plugin API 43 or newer, and `fastfetch`.

```sh
noctalia msg plugins source add ajsem-system-menu git https://github.com/ajsem1337/system-menu.git
noctalia msg plugins enable ajsem1337/system-menu
```

## Usage

1. Add `ajsem1337/system-menu:button` in bar settings.
2. Choose your applications under **Settings → Plugins → System Menu**.

All settings and examples: [plugin guide](system-menu/README.md).
Commands it runs and data it reads: [OPERATIONS.md](system-menu/OPERATIONS.md).

## License

MIT: [LICENSE](LICENSE). Inspired by [GNOME Logo Menu](https://github.com/Aryan20/Logomenu).

---

<p align="center"><sub>Built by <a href="https://github.com/ajsem1337">ajsem</a> with AI assistance.</sub></p>
