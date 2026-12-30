<a name="zh-cn"></a>

<p align="center"><img src="docs/brand/cover.png" width="100%" alt="Strelitzia · 向下扎根，向上生长，飞往群星。"></p>

**简体中文** · [English](#english) · [下载 0.2.5](#下载) · [发行说明](https://github.com/VioletStrelitzia/Strelitzia/releases/tag/v0.2.5) · [使用手册](MANUAL.zh-CN.md) · [MITNC-1.1](LICENSE)

**Strelitzia（鹤望兰）** 是一款轻量的原生编辑工作站。在同一个窗口里读书、写 Markdown、运行代码，或对照数据表和 Agent 轨迹。

> **0.2.6 本地预览**　首页「打开示例」可直接试读 EPUB、标记 PDF，或在 [Excel 工作簿](docs/example/Spiral/Angles.xlsx)里选几列另存为 CSV。新增[传统 MOBI 与批注导出](docs/reading.md)、[NumPy 和 Parquet 预览](docs/data-views.md)，支持拖入离线模块。[查看实际窗口与操作记录](docs/experience.md)。下方公开下载仍为 0.2.5。

**0.2.5** 新增 10 个可独立启用的语言模块。Full 和 Lite 都能阅读 EPUB、FB2、CBZ 和 PDF，给文字和插图划重点、写评论。

![在《叶片之间的黄金角》中标记段落，右侧批注可跳回原文](docs/brand/reader-screen.png)

## 下载

**0.2.5** · Full 内置轨迹阅读与 SSH / SFTP。Lite 可按需安装右栏对应平台的模块。升级 Lite 时请选用本版配套的 `.vmod`。

| 平台 · x64 | Full | Lite | Lite 专用模块 |
|---|---|---|---|
| Windows | [安装版](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-windows-x64-setup.exe) · [便携 ZIP](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-windows-x64.zip) | [安装版](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-windows-x64-lite-setup.exe) · [便携 ZIP](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-windows-x64-lite.zip) | [轨迹](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-windows-x64-lite-trajectory.vmod) · [SSH / SFTP](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-windows-x64-lite-ssh.vmod) |
| Linux | [tar.xz](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-linux-x64.tar.xz) | [tar.xz](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-linux-x64-lite.tar.xz) | [轨迹](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-linux-x64-lite-trajectory.vmod) · [SSH / SFTP](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-linux-x64-lite-ssh.vmod) |

**运行代码**　按 `Ctrl+Shift+M` 选择语言即可，也可以下载[全部 10 个语言模块](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-runners.zip)。两版均使用本机工具链，需自行安装解释器或编译器。

<details>
<summary>单独下载语言模块 · Windows 和 Linux 通用</summary>

[Python](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-runner-python.vmod) · [JavaScript](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-runner-javascript.vmod) · [TypeScript](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-runner-typescript.vmod) · [C](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-runner-c.vmod) · [C++](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-runner-cpp.vmod) · [Rust](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-runner-rust.vmod) · [Go](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-runner-go.vmod) · [Java](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-runner-java.vmod) · [Bash](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-runner-bash.vmod) · [Ruby](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-runner-ruby.vmod)

[所需工具及支持的文件类型](docs/modules.md#按语言运行代码) · [离线安装](docs/modules.md#安装和切换轨迹与-ssh)

</details>

Windows 便携版请完整解压，再运行 `Violet.exe`。安装包尚未签名，已在 Wine 下验证，仍需 Windows 真机验证。Linux 解压后运行 `./violet`，可用 `./install-desktop.sh` 注册桌面入口。

[SHA-256 校验](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-SHA256SUMS.txt) · [源码](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-source.tar.gz) · [验证记录](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-verification.json) · [Windows 说明](docs/windows.md) · [版本记录](CHANGELOG.md) · [品牌资源](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-brand.zip)

## 从一片叶子开始

1. **读一段书。** 下载[《叶片之间的黄金角》](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-Golden-angle-zh-CN.epub)并拖入窗口。`Ctrl+F` 搜索全书，`F3` 跳到下一处。选中文字按 `Ctrl+Alt+H` 高亮，按 `Ctrl+Alt+C` 写评论。
2. **试一段代码。** 打开[黄金角示例](docs/example/Spiral/angles.py)，或在首页选择「打开示例」中的 Python。按 `Ctrl+F5` 确认运行，`Shift+F5` 停止。未保存内容使用临时副本。程序以你的权限执行，请只运行可信代码。
3. **回到原文。** 打开独立 PDF，选择文字或拖动框选扫描页。用 `Ctrl+Enter` 保存评论，`Ctrl+Alt+Y` 列出批注。批注单独保存在本机，原文件保持不变。[阅读与备份](docs/reading.md)

<table>
  <tr>
    <td width="50%"><a href="docs/brand/code-screen.png"><img src="docs/brand/code-screen.png" width="100%" alt="在输出面板中查看五片叶子的坐标"></a></td>
    <td width="50%"><a href="docs/brand/pdf-screen.png"><img src="docs/brand/pdf-screen.png" width="100%" alt="选中 PDF 段落高亮，在右侧查看批注"></a></td>
  </tr>
  <tr>
    <td align="center">运行 Python 文件 · <kbd>Ctrl</kbd> + <kbd>F5</kbd></td>
    <td align="center">给 PDF 写批注 · <kbd>Ctrl</kbd> + <kbd>Alt</kbd> + <kbd>C</kbd></td>
  </tr>
</table>

## 工作区里的几种文件

- **笔记与论文**　Markdown 原位编辑、公式、表格、Mermaid、双链和大纲。[笔记示例](docs/example/Spiral/观察笔记.md)中的公式可以点击编辑。TeX 和 PDF 文字层的可用功能取决于平台和本机工具。
- **代码与项目**　用 Tree-sitter 导航符号，检查 Git 差异，或通过 OpenSSH 连接远程目录。`Ctrl+P` 查找文件，`Alt+Enter` 在另一栏打开。
- **数据与配置**　在 CSV / TSV、JSON、TOML 和 YAML 的结构化视图中定位搜索结果。`Ctrl+Shift+F` 搜索文件名和正文，`Ctrl+Shift+H` 预览替换，应用后手动保存。
- **Agent 轨迹**　按角色或事件筛选消息，跟踪工具调用和返回值。编辑时使用副本，分享前检查脱敏结果。

[Markdown 与代码分屏](docs/brand/spiral-zh.png) · [检索与替换](docs/workspace.md) · [表格与结构化数据](docs/data-views.md) · [轨迹阅读](docs/trajectories.md) · [SSH](docs/ssh.md) · [主题与图标](docs/brand.md)

<table>
  <tr>
    <td width="50%"><img src="docs/brand/observations.png" alt="CSV table"></td>
    <td width="50%"><img src="docs/brand/session.png" alt="Agent trajectory with tool calls"></td>
  </tr>
</table>

## 体积与验证

0.2.5 的 Linux 主程序为 48.17 MiB（Full）和 47.39 MiB（Lite），Windows 为 36.93 MiB 和 36.28 MiB。[本版验证记录](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-verification.json)包含各语言运行、阅读与批注检查。本轮未测启动耗时和整进程内存。[历史性能数据](docs/performance.md)按版本和测试条件区分。

## 从源码构建

需要 Rust 1.100+ 和平台开发依赖。Linux 需要 C/C++ 工具链、pkg-config、Fontconfig、XKB、Wayland、XCB 等开发文件及可用的图形驱动。Windows 请看[构建步骤](docs/windows.md#从源码构建)。

```sh
cargo build --release --locked -p violet-app
./target/release/violet docs/example/Spiral "docs/example/Spiral/观察笔记.md"
```

[完整使用手册](MANUAL.zh-CN.md) · [配置示例](docs/settings.example.toml) · [贡献指南](CONTRIBUTING.md) · [安全问题](SECURITY.md)

## 许可

本项目的自有代码和内容按 [MIT + No Capture（MITNC-1.1）](LICENSE)公开源码。请先阅读第 2 节的授权限制。第三方代码与字体保留[各自的许可](THIRD_PARTY_NOTICES.md)。

0.2.5 的标签和发行包均采用 1.1。0.1.0 至 0.2.4 的原标签与原包沿用 1.0，标有 `MITNC-1.1` 的补发包采用 1.1。[发行与许可说明](DISTRIBUTION.md)

[English ↓](#english) · [返回顶部 ↑](https://github.com/VioletStrelitzia/Strelitzia#zh-cn)

---

## English

[简体中文](https://github.com/VioletStrelitzia/Strelitzia#zh-cn) · **English** · [Download 0.2.5](#download) · [Release notes](https://github.com/VioletStrelitzia/Strelitzia/releases/tag/v0.2.5) · [Quick tour](#try-it) · [MITNC-1.1](LICENSE)

**Strelitzia** is a lightweight, native editing workstation for reading, writing Markdown, running code and exploring data and agent sessions in one window.

> **0.2.6 local preview** · Choose **Open an example** to try EPUB, PDF annotations or the [Excel workbook](docs/example/Spiral/Angles.xlsx). Drag across cells to copy a range, or press Ctrl+Enter to edit a CSV copy. This build also opens classic MOBI, NumPy arrays and Parquet schemas. Data previews for Parquet, Feather and legacy XLS use local Python libraries on request. [See the new workflows](docs/experience.md). Public downloads below are still 0.2.5.

**New in 0.2.5** · Enable ten language runners individually. Read EPUB, FB2, CBZ and PDF in either edition, highlight passages and leave comments on text or figures.

![Two highlights in The Golden Angle with comments beside the text](docs/brand/reader-screen-en.png)

## Download

**0.2.5** · Full includes agent trajectories and SSH / SFTP. Lite lets you install either module from the last column. When upgrading Lite, use the matching `.vmod` files for this release and platform.

| Platform · x64 | Full | Lite | Lite modules |
|---|---|---|---|
| Windows | [Installer](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-windows-x64-setup.exe) · [Portable ZIP](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-windows-x64.zip) | [Installer](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-windows-x64-lite-setup.exe) · [Portable ZIP](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-windows-x64-lite.zip) | [Trajectories](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-windows-x64-lite-trajectory.vmod) · [SSH / SFTP](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-windows-x64-lite-ssh.vmod) |
| Linux | [tar.xz](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-linux-x64.tar.xz) | [tar.xz](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-linux-x64-lite.tar.xz) | [Trajectories](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-linux-x64-lite-trajectory.vmod) · [SSH / SFTP](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-linux-x64-lite-ssh.vmod) |

**Run code** · Choose a language with `Ctrl+Shift+M` or download [all ten language modules](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-runners.zip). Install the interpreter or compiler separately and make it available on your PATH.

<details>
<summary>Individual language modules for Windows and Linux</summary>

[Python](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-runner-python.vmod) · [JavaScript](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-runner-javascript.vmod) · [TypeScript](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-runner-typescript.vmod) · [C](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-runner-c.vmod) · [C++](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-runner-cpp.vmod) · [Rust](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-runner-rust.vmod) · [Go](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-runner-go.vmod) · [Java](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-runner-java.vmod) · [Bash](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-runner-bash.vmod) · [Ruby](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-runner-ruby.vmod)

Python uses Python 3.7 or later. JavaScript and TypeScript use Node.js, with Node 24 recommended for TypeScript. C and C++ use GCC or Clang. The other modules use rustc, Go, JDK 11 or later, Bash and Ruby.

</details>

On Windows, extract the whole portable ZIP and run `Violet.exe`. Windows packages are unsigned and were tested in Wine. Native Windows validation is pending. On Linux, unpack the archive and run `./violet`. Run `./install-desktop.sh` to register the desktop launcher.

[SHA-256 checksums](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-SHA256SUMS.txt) · [Source](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-source.tar.gz) · [Verification record](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-verification.json) · [Distribution guide](DISTRIBUTION.md) · [Changelog](CHANGELOG.md) · [Brand kit](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-brand.zip)

## Try it

1. **Read a chapter.** Drag [*The Golden Angle*](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-Golden-angle-en.epub) into the window. Search the book with `Ctrl+F` and move between matches with `F3`. Select a passage, then press `Ctrl+Alt+H` to highlight it or `Ctrl+Alt+C` to comment.
2. **Run the calculation.** Open [the Python example](docs/example/Spiral/angles-en.py) or choose **Open an example** on the welcome screen. Press `Ctrl+F5` to review and run a file, then `Shift+F5` to stop. Unsaved edits run from a temporary copy. Run only trusted code, since it has your permissions.
3. **Revisit a passage.** Open a standalone PDF and select words or drag a rectangle on a scanned page. Save a comment with `Ctrl+Enter`. Press `Ctrl+Alt+Y` to see your annotations and jump back to the page. Notes stay on your device in a separate file.

<table>
  <tr>
    <td width="50%"><a href="docs/brand/code-screen-en.png"><img src="docs/brand/code-screen-en.png" width="100%" alt="Python source with five leaf coordinates in the output panel"></a></td>
    <td width="50%"><a href="docs/brand/pdf-screen-en.png"><img src="docs/brand/pdf-screen-en.png" width="100%" alt="A PDF passage highlighted with a comment in the sidebar"></a></td>
  </tr>
  <tr>
    <td align="center">Run a Python file · <kbd>Ctrl</kbd> + <kbd>F5</kbd></td>
    <td align="center">Annotate a PDF · <kbd>Ctrl</kbd> + <kbd>Alt</kbd> + <kbd>C</kbd></td>
  </tr>
</table>

## What you can work on

- **Writing and research.** Edit Markdown in place with equations, checklists, tables, Mermaid diagrams and wiki links. Click the equation in the [field notes](docs/example/Spiral/Field-notes.md) to edit it. TeX and PDF text features depend on the platform and local tools.
- **Code and projects.** Navigate symbols with Tree-sitter, inspect Git diffs or connect over OpenSSH. Find a file with `Ctrl+P` and press `Alt+Enter` to open it in a second pane.
- **Data and configuration.** Search CSV, TSV, JSON, TOML and YAML without losing the current view. Use `Ctrl+Shift+F` for filenames and contents, and `Ctrl+Shift+H` to preview replacements before applying them to unsaved buffers.
- **Agent sessions.** Read messages alongside tool calls and results. Work on copies and review redactions before sharing.

[Side-by-side editing](docs/brand/spiral-en.png) · [Workspace](docs/workspace.md) · [Data views](docs/data-views.md) · [Trajectories](docs/trajectories.md) · [SSH](docs/ssh.md) · [Visual identity](docs/brand.md)

<table>
  <tr>
    <td width="50%"><img src="docs/brand/observations.png" alt="CSV table"></td>
    <td width="50%"><img src="docs/brand/session.png" alt="Agent trajectory with tool calls"></td>
  </tr>
</table>

## Size and verification

The Linux executables are 48.17 MiB (Full) and 47.39 MiB (Lite). On Windows they are 36.93 MiB and 36.28 MiB. The [0.2.5 verification record](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-verification.json) covers language runners, reading and annotations. This release has no new startup or process memory benchmarks. [Earlier measurements](docs/performance.md) identify each build and test environment.

## Build from source

Use Rust 1.100+ and the native development packages for your platform. Linux needs a C/C++ toolchain, pkg-config, Fontconfig, XKB, Wayland and XCB development files, and a working graphics driver. See the [Windows build instructions](docs/windows.md#从源码构建).

```sh
cargo build --release --locked -p violet-app
./target/release/violet docs/example/Spiral "docs/example/Spiral/Field-notes.md"
```

[Chinese manual](MANUAL.zh-CN.md) · [Settings](docs/settings.example.toml) · [Contributing](CONTRIBUTING.md) · [Security](SECURITY.md) · [Changelog](CHANGELOG.md)

## License

Strelitzia is source-available under [MIT + No Capture (MITNC-1.1)](LICENSE). Read Section 2 for the exclusions. [Third-party code and fonts](THIRD_PARTY_NOTICES.md) retain their own licenses.

The 0.2.5 tag and packages use MITNC-1.1. For 0.1.0 through 0.2.4, the original tags and downloads retain MITNC-1.0. Those releases also offer reissues labeled `MITNC-1.1`. [Distribution and licensing](DISTRIBUTION.md)

[简体中文 ↑](https://github.com/VioletStrelitzia/Strelitzia#zh-cn) · [Back to English ↑](#english)
