<a name="zh-cn"></a>

<p align="center"><img src="docs/brand/cover.png" width="100%" alt="Strelitzia · 向下扎根，向上生长，飞往群星。"></p>

**简体中文** · [English](#english) · [下载 0.2.4](https://github.com/VioletStrelitzia/Strelitzia/releases/tag/v0.2.4) · [使用手册](MANUAL.zh-CN.md) · [版本记录](CHANGELOG.md) · [MITNC-1.1](LICENSE)

**Strelitzia（鹤望兰）** 是一款轻量的原生编辑工作站。读一段笔记，顺着链接打开代码，再对照数据和 Agent 轨迹。所有文件都留在同一个窗口里。

![在鹤望兰中并排阅读黄金角笔记与 Python 代码](docs/brand/spiral-zh.png)

**0.2.5 源码版**　现在可按语言启用[代码运行](docs/modules.md#按语言运行代码)，或打开[电子书](docs/reading.md)给段落、插图和 PDF 写批注。试读[《叶片之间的黄金角》](docs/example/Spiral/Golden-angle.epub)。

## 下载 · 0.2.4 · MITNC-1.1

| 平台 · x64 | Full | Lite |
|---|---|---|
| Windows 安装版 | [Full ↗](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.4/Strelitzia-0.2.4-MITNC-1.1-windows-x64-setup.exe) | [Lite ↗](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.4/Strelitzia-0.2.4-MITNC-1.1-windows-x64-lite-setup.exe) |
| Windows 便携版 | [Full ↗](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.4/Strelitzia-0.2.4-MITNC-1.1-windows-x64.zip) | [Lite ↗](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.4/Strelitzia-0.2.4-MITNC-1.1-windows-x64-lite.zip) |
| Linux 压缩包 | [Full ↗](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.4/Strelitzia-0.2.4-MITNC-1.1-linux-x64.tar.xz) | [Lite ↗](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.4/Strelitzia-0.2.4-MITNC-1.1-linux-x64-lite.tar.xz) |

**大多数人可以直接选 Full**，它内置轨迹阅读和 SSH。Lite 保留 Markdown、代码、数据、TeX、PDF、本地工作区和 Git，需要时再从[同版本发布页](https://github.com/VioletStrelitzia/Strelitzia/releases/tag/v0.2.4)下载对应平台、带有 `MITNC-1.1` 标识的轨迹或 SSH 模块，通过 `Ctrl+Shift+M` 安装。

Windows 安装包尚未签名。安装和界面在 Wine 下检查过，仍需在 Windows 真机验证。便携版请完整解压后运行 `Violet.exe`。Linux 解压后运行 `./violet`，可选运行 `./install-desktop.sh`。命令和配置目录沿用原名 Violet。

[1.1 源码包](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.4/Strelitzia-0.2.4-MITNC-1.1-source.tar.gz) · [校验文件](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.4/Strelitzia-0.2.4-MITNC-1.1-SHA256SUMS.txt) · [版本来源与下载核对](DISTRIBUTION.md) · [Windows 说明](docs/windows.md) · [离线模块](docs/modules.md)

## 从一片叶子开始

1. 打开[黄金角示例](docs/example/Spiral/观察笔记.md)，按 `Ctrl+Shift+E` 进入阅读模式。切回「编辑」后，点一下公式即可修改源码，移开光标就会重新排版。
2. 按 `Ctrl+P`，输入 `spiral.py`，用 `Alt+Enter` 在另一栏打开[代码](docs/example/Spiral/spiral.py)。试着比较 90°、120° 和黄金角的排列。
3. 打开[数据表](docs/example/Spiral/angles.csv)，按 `Ctrl+Shift+F` 查找文件名与正文。`Ctrl+Shift+H` 可预览替换，勾选后先修改缓冲区，确认后再手动保存。

只装了程序也可以在首页选择「打开示例」。每次都会创建一份可编辑的副本。

## 工作区里的几种文件

- **笔记与论文**　Markdown 原位编辑、数学公式、任务列表、表格、Mermaid、双链和大纲。TeX 与 PDF 的可用功能取决于平台及本机工具。
- **代码与项目**　Tree-sitter 高亮与符号导航。查看 Git 差异，比较工作副本与磁盘内容，或通过系统 OpenSSH 连接远程目录。
- **数据与配置**　在 CSV / TSV 表格、JSON、TOML、YAML 结构视图和源码之间切换。点击查找结果可以保留当前视图。
- **Agent 轨迹**　浏览消息、工具调用与返回值，按角色或事件筛选，联动原始字段。处理真实会话时使用副本，分享前检查脱敏结果。

[写作和检索](docs/workspace.md) · [表格与结构化数据](docs/data-views.md) · [轨迹阅读](docs/trajectories.md) · [SSH](docs/ssh.md) · [主题与图标](docs/brand.md)

<table>
  <tr>
    <td width="50%"><img src="docs/brand/observations.png" alt="CSV table"></td>
    <td width="50%"><img src="docs/brand/session.png" alt="Agent trajectory with tool calls"></td>
  </tr>
</table>

## 性能记录

[历史测量](docs/performance.md)保留测试条件、样本与慢帧。[0.2.0 的报告](https://github.com/VioletStrelitzia/Strelitzia/releases/tag/v0.2.0)区分应用首绘、外部可见时间和文档可编辑时间。0.2.4 的发布重点是视觉设计，旧版数据不代表当前版本。

## 从源码构建

需要 Rust 1.100+ 和平台开发依赖。Linux 需要 C/C++ 工具链、pkg-config、Fontconfig、XKB、Wayland、XCB 等开发文件及可用的图形驱动。Windows 请看[构建步骤](docs/windows.md#从源码构建)。

```sh
cargo build --release --locked -p violet-app
./target/release/violet docs/example/Spiral "docs/example/Spiral/观察笔记.md"
```

[完整使用手册](MANUAL.zh-CN.md) · [配置示例](docs/settings.example.toml) · [贡献指南](CONTRIBUTING.md) · [安全问题](SECURITY.md)

## 许可

本项目的自有代码和内容按 [MIT + No Capture（MITNC-1.1）](LICENSE)公开源码。请先阅读第 2 节的授权限制。第三方代码与字体保留[各自的许可](THIRD_PARTY_NOTICES.md)。

主分支与文件名含 `MITNC-1.1` 的补发包采用 1.1。原标签、GitHub 根据旧标签生成的源码和未加标记的原始下载仍按发布时的 MITNC-1.0 提供。

[English ↓](#english) · [返回顶部 ↑](https://github.com/VioletStrelitzia/Strelitzia#zh-cn)

---

## English

[简体中文](https://github.com/VioletStrelitzia/Strelitzia#zh-cn) · **English** · [Download 0.2.4](https://github.com/VioletStrelitzia/Strelitzia/releases/tag/v0.2.4) · [Quick tour](#try-it) · [Releases](https://github.com/VioletStrelitzia/Strelitzia/releases) · [MITNC-1.1](LICENSE)

**Strelitzia** is a lightweight, native editor for notes, code, data and agent trajectories. Follow a link from a Markdown note into the function it describes, then open the results beside it.

![The golden angle, from a Markdown note to Python in a second pane](docs/brand/spiral-en.png)

**In the 0.2.5 source tree** you can run local files with [per-language modules](docs/modules.md#按语言运行代码) and annotate [EPUB, FB2, CBZ and PDF](docs/reading.md) in both editions. Try [The Golden Angle](docs/example/Spiral/Golden-angle.epub).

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

[简体中文 ↑](https://github.com/VioletStrelitzia/Strelitzia#zh-cn) · [Back to English ↑](#english)
