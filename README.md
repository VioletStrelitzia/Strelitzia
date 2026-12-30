<p align="center"><img src="docs/brand/cover.png" width="100%" alt="Strelitzia · Root deep. Grow skyward. Fly to the stars."></p>

**English** · [简体中文](README.zh-CN.md) · [Download 0.2.4](https://github.com/VioletStrelitzia/Strelitzia/releases/tag/v0.2.4) · [Quick tour](#try-it) · [Releases](https://github.com/VioletStrelitzia/Strelitzia/releases) · [MITNC-1.1](LICENSE)

**Strelitzia** is a lightweight, native editor for notes, code, data and agent trajectories. Follow a link from a Markdown note into the function it describes, then open the results beside it.

![The golden angle, from a Markdown note to Python in a second pane](docs/brand/spiral-en.png)

## Download · 0.2.4 · MITNC-1.1

| Platform · x64 | Full | Lite |
|---|---|---|
| Windows installer | [Full ↗](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.4/Strelitzia-0.2.4-MITNC-1.1-windows-x64-setup.exe) | [Lite ↗](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.4/Strelitzia-0.2.4-MITNC-1.1-windows-x64-lite-setup.exe) |
| Windows portable | [Full ↗](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.4/Strelitzia-0.2.4-MITNC-1.1-windows-x64.zip) | [Lite ↗](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.4/Strelitzia-0.2.4-MITNC-1.1-windows-x64-lite.zip) |
| Linux archive | [Full ↗](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.4/Strelitzia-0.2.4-MITNC-1.1-linux-x64.tar.xz) | [Lite ↗](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.4/Strelitzia-0.2.4-MITNC-1.1-linux-x64-lite.tar.xz) |

**Choose Full** for built-in trajectory reading and SSH. Lite keeps Markdown, code, structured data, TeX and PDF tools, local workspaces and Git. Select a `MITNC-1.1` module from the [same release and platform](https://github.com/VioletStrelitzia/Strelitzia/releases/tag/v0.2.4) with `Ctrl+Shift+M`.

Windows builds are unsigned. Installation and UI checks ran under Wine. Native Windows validation is pending. Extract the entire portable ZIP and run `Violet.exe`. On Linux, unpack the archive and run `./violet`. Run `./install-desktop.sh` to register the launcher. The executable and configuration paths retain the original name, Violet.

[1.1 source archive](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.4/Strelitzia-0.2.4-MITNC-1.1-source.tar.gz) · [SHA-256 checksums](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.4/Strelitzia-0.2.4-MITNC-1.1-SHA256SUMS.txt) · [Provenance and verification](DISTRIBUTION.md) · [Windows guide](docs/windows.md) · [Offline modules](docs/modules.md)

## Try it

1. Open the [field notes](docs/example/Spiral/Field-notes.md). In live preview, click the equation to edit its source. Move the cursor away to see it typeset again.
2. Press `Ctrl+P`, type `spiral.py` and press `Alt+Enter` to open the [generator](docs/example/Spiral/spiral.py) beside the note. Compare a quarter turn with the golden angle.
3. Open the [table](docs/example/Spiral/angles.csv). Use `Ctrl+Shift+F` to find file names and text. Try `Ctrl+Shift+H` to review changes by file or match. Apply edits to buffers and save when ready.

With just the app installed, select **Open an example** on the welcome screen for a fresh, editable copy.

## What you can work on

- **Writing and research.** Edit Markdown in place with equations, checklists, tables, Mermaid diagrams, wiki links and an outline. TeX and PDF features depend on the platform and local tools.
- **Code and projects.** Navigate syntax and symbols with Tree-sitter. Inspect Git diffs, compare a file with its on-disk copy or connect to a remote folder through OpenSSH.
- **Data and configuration.** Move between CSV or TSV grids, JSON, TOML and YAML trees, and the original source. Search hits keep the current view.
- **Agent sessions.** Read messages alongside tool calls and results, filter events and edit fields in their original context. Work on copies and review redactions before sharing.

[Workspace guide](docs/workspace.md) · [Data views](docs/data-views.md) · [Trajectories](docs/trajectories.md) · [SSH](docs/ssh.md) · [Visual identity](docs/brand.md)

<table>
  <tr>
    <td width="50%"><img src="docs/brand/observations.png" alt="CSV table"></td>
    <td width="50%"><img src="docs/brand/session.png" alt="Agent trajectory with tool calls"></td>
  </tr>
</table>

## Measurements

Historical reports include sample counts, slow frames and the exact builds measured. [Violet 0.2.0](https://github.com/VioletStrelitzia/Strelitzia/releases/tag/v0.2.0) separates the first draw callback, visible text and readiness for input. Those results apply to that build. [Methods and raw data →](docs/performance.md)

## Build from source

Use Rust 1.100+ and the native development packages for your platform. Linux needs a C/C++ toolchain, pkg-config, Fontconfig, XKB, Wayland and XCB development files, and a working graphics driver. See the [Windows build instructions](docs/windows.md#从源码构建).

```sh
cargo build --release --locked -p violet-app
./target/release/violet docs/example/Spiral "docs/example/Spiral/Field-notes.md"
```

[Chinese manual](MANUAL.zh-CN.md) · [Settings](docs/settings.example.toml) · [Contributing](CONTRIBUTING.md) · [Security](SECURITY.md) · [Changelog](CHANGELOG.md)

## License

Strelitzia is source-available under [MIT + No Capture (MITNC-1.1)](LICENSE). Read Section 2 for the exclusions. [Third-party code and fonts](THIRD_PARTY_NOTICES.md) retain their own licenses.

The main branch and packages marked `MITNC-1.1` use version 1.1. Original tags, GitHub’s automatic source downloads for those tags and the original unmarked packages retain their MITNC-1.0 terms.
