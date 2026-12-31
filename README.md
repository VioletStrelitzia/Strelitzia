<a name="zh-cn"></a>

<p align="center"><img src="docs/brand/cover.png" width="100%" alt="Strelitzia · 向下扎根，向上生长，飞往群星。"></p>

**简体中文** · [English](#english) · [下载 0.2.5](#下载) · [0.2.6 预览](#源码预览) · [使用手册](MANUAL.zh-CN.md) · [更新记录](CHANGELOG.md) · [MITNC-1.1](LICENSE)

**Strelitzia（鹤望兰）** 是一款轻量的原生编辑工作站。把笔记和代码并排打开，运行脚本核对表格里的数字，再回到论文里给那张图写一条批注。

## 下载

**当前发行版为 [0.2.5](https://github.com/VioletStrelitzia/Strelitzia/releases/tag/v0.2.5)**。 如果要打开 Excel、NumPy 或传统 MOBI 文件，请先看 [0.2.6 源码预览](#源码预览)。

两版都能编辑 Markdown、代码和 CSV，阅读电子书与 PDF。要直接使用 Agent 轨迹和 SSH，选 **Full**。只做本地编辑可以选 **Lite**，以后按需安装右栏的模块。

| 系统（x64） | Full | Lite | Lite 专用模块 |
| --- | --- | --- | --- |
| Windows | [安装版](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-windows-x64-setup.exe) · [便携 ZIP](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-windows-x64.zip) | [安装版](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-windows-x64-lite-setup.exe) · [便携 ZIP](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-windows-x64-lite.zip) | [轨迹](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-windows-x64-lite-trajectory.vmod) · [SSH / SFTP](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-windows-x64-lite-ssh.vmod) |
| Linux | [tar.xz](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-linux-x64.tar.xz) | [tar.xz](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-linux-x64-lite.tar.xz) | [轨迹](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-linux-x64-lite-trajectory.vmod) · [SSH / SFTP](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-linux-x64-lite-ssh.vmod) |

- **Windows**　运行安装程序，或完整解压 ZIP 后打开 `Violet.exe`。安装包尚未签名。已在 Wine 下检查，仍待 Windows 真机验证。[Windows 说明](docs/windows.md)
- **Linux**　解压后在包内运行 `./violet`。需要桌面入口时，在同一目录运行 `./install-desktop.sh`。
- **Lite 模块**　按 `Ctrl+Shift+M`，点击模块旁的文件夹图标，选择同版本、同平台的 `.vmod` 文件。[安装步骤](docs/modules.md#安装和切换轨迹与-ssh)

[SHA-256 校验](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-SHA256SUMS.txt) · [0.2.5 源码](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-source.tar.gz) · [验证记录](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-verification.json) · [品牌资源](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-brand.zip)

<details>
<summary>运行代码所需的工具和 10 个离线语言模块</summary>

两版都附带语言模块，按 `Ctrl+Shift+M` 即可逐个安装。请先安装对应的解释器或编译器，并确保 Strelitzia 能从 `PATH` 找到它。模块只定义如何调用工具。

需要单独传输时，可下载[全部语言模块](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-runners.zip)，或按语言选择。0.2.5 需先解压合集，在模块面板中选择单个文件。

| 语言模块（Windows 与 Linux 通用） | 本机工具 |
| --- | --- |
| [Python](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-runner-python.vmod) | Python 3.7+ |
| [JavaScript](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-runner-javascript.vmod) · [TypeScript](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-runner-typescript.vmod) | Node.js，TypeScript 建议使用 Node.js 24+ |
| [C](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-runner-c.vmod) · [C++](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-runner-cpp.vmod) | GCC 或 Clang |
| [Rust](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-runner-rust.vmod) · [Go](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-runner-go.vmod) · [Java](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-runner-java.vmod) | 分别使用 rustc、Go、JDK 11+ |
| [Bash](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-runner-bash.vmod) · [Ruby](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-runner-ruby.vmod) | 分别使用 Bash、Ruby |

[支持的扩展名、运行限制与排错](docs/modules.md#按语言运行代码)

</details>

## 从一片叶子开始

两片相邻的叶子转过多少度，才不容易彼此遮挡？用同一组示例，在 0.2.5 里试着读、算、记。

1. **读一章。** 把[《叶片之间的黄金角》](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-Golden-angle-zh-CN.epub)拖入窗口。按 `Ctrl+F` 搜索「角度」，用 `F3` 跳到下一处。
2. **算一遍。** 查看并保存[黄金角脚本](docs/example/Spiral/angles.py)，用 Strelitzia 打开，按 `Ctrl+F5` 确认运行。输出应包含 `137.508°` 和前五片叶子的坐标。`Shift+F5` 可停止程序。代码以当前用户权限运行，请只运行可信文件。
3. **对照插图。** 打开[两页 PDF](docs/example/Spiral/Spiral-study.pdf)，框选右边的螺旋图，按 `Ctrl+Alt+C` 写评论，`Ctrl+Enter` 保存。`Ctrl+Alt+Y` 打开批注列表。批注单独保存在本机，[备份时请一起复制](docs/reading.md#批注保存在哪里)。

[![黄金角实验的 Markdown 笔记和 Python 源码并排显示](docs/brand/spiral-zh.png)](docs/example/Spiral/观察笔记.md)

## 源码预览

`main` 上的 **0.2.6** 可以[从源码构建](#从源码构建)。下列功能还未包含在上方 0.2.5 下载包中。

| 想做什么 | 在 0.2.6 里试一试 |
| --- | --- |
| 取出一块 Excel 数据 | 选择「打开示例 → Excel」，在第一张表拖选 `A10:E13`，按 `Ctrl+Enter` 创建 4 行 5 列的 CSV 草稿。原工作簿保持只读。[支持范围](docs/data-views.md) |
| 打开科学数据 | 直接查看 NPY、NPZ 和 Parquet 字段结构。预览 Parquet 数据、Feather V2 或 Arrow IPC 需本机 PyArrow 21+，旧 XLS 需 xlrd。[工具与上限](docs/data-views.md#按需预览数据) |
| 整理读书笔记 | 支持未加密的传统 MOBI 和 PalmDOC。按 `Ctrl+G` 跳到章节或 PDF 页，点击高亮读完整评论，在批注栏导出 Markdown 草稿。[阅读指南](docs/reading.md) |
| 运行和排错 | 拖入 `.vmod` 或语言合集，校验后安装。运行前查看本机工具，按 `Ctrl+Alt+Enter` 聚焦输入行，点击带箭头的诊断跳回源码。[模块指南](docs/modules.md) |

<table>
  <tr>
    <td width="50%"><a href="docs/brand/0.2.6-ui-grid.png"><img src="docs/brand/0.2.6-ui-grid.png" width="100%" alt="在 Excel 表格中选中转角为 137.508° 的四组数据"></a></td>
    <td width="50%"><a href="docs/brand/0.2.6-ui-pdf.png"><img src="docs/brand/0.2.6-ui-pdf.png" width="100%" alt="PDF 的标题和插图分别高亮，右栏展开了插图评论"></a></td>
  </tr>
  <tr>
    <td align="center"><a href="docs/example/Spiral/Angles.xlsx">黄金角工作簿</a> · 选区转 CSV</td>
    <td align="center"><a href="docs/example/Spiral/Spiral-study.pdf">PDF 示例</a> · 文字和区域批注</td>
  </tr>
</table>

[运行面板](docs/brand/0.2.6-ui-run.png) · [电子书批注](docs/brand/0.2.6-ui-book.png) · [实际操作与验证](docs/experience.md)

## 工作区里的几种文件

| 工作 | 常用入口 |
| --- | --- |
| [Markdown 写作](MANUAL.zh-CN.md#阅读和编辑) | `Ctrl+E` 切换源码与原位编辑，`Ctrl+Shift+B` 查看大纲。支持公式、任务列表、表格、双链与 Mermaid。 |
| [代码导航](MANUAL.zh-CN.md#轻量代码编辑) | `Ctrl+P` 找文件，`Alt+Enter` 在另一栏打开，`Ctrl+T` 查找工作区符号。 |
| [结构化数据](docs/data-views.md) | 直接编辑 CSV、TSV，在 JSON、TOML、YAML 中展开字段。 |
| [工作区与 Git](docs/workspace.md) | `Ctrl+Shift+F` 搜索文件名和正文，`Ctrl+Shift+H` 预览替换，勾选后应用到缓冲区，手动保存。 |
| [Agent 轨迹](docs/trajectories.md)与 [SSH](docs/ssh.md) | 用 Full 或装有对应模块的 Lite。按角色和工具查阅轨迹，编辑前保留副本。`Ctrl+Alt+O` 打开远程连接。 |

## 体积与验证

0.2.5 主程序大小（Full / Lite）为 Linux **48.17 / 47.39 MiB**、Windows **36.93 / 36.28 MiB**。这是解压后的文件大小。[0.2.6 构建记录](docs/modules.md)与[历史性能测量](docs/performance.md)分别列出。0.2.6 没有新的启动或整进程内存基准。

## 从源码构建

在仓库根目录运行以下命令构建 Linux Full。需要 Rust 1.100+、C/C++ 工具链、pkg-config、Fontconfig、XKB、Wayland 和 XCB 开发文件，以及可用的图形驱动。

```sh
cargo build --release --locked -p violet-app
./target/release/violet docs/example/Spiral "docs/example/Spiral/观察笔记.md"
```

[Windows 构建](docs/windows.md#从源码构建) · [Lite 与原生模块构建](docs/modules.md#接口和构建) · [配置示例](docs/settings.example.toml) · [贡献指南](CONTRIBUTING.md) · [安全问题](SECURITY.md)

## 许可

项目自有代码和内容以 [MIT + No Capture（MITNC-1.1）](LICENSE) 公开源码。使用前请阅读第 2 节的授权限制。[第三方代码与字体](THIRD_PARTY_NOTICES.md)保留各自许可。历史标签与补发包的区别见[发行说明](DISTRIBUTION.md)。

[English ↓](#english) · [返回顶部 ↑](https://github.com/VioletStrelitzia/Strelitzia#zh-cn)

---

## English

[简体中文](https://github.com/VioletStrelitzia/Strelitzia#zh-cn) · **English** · [Download 0.2.5](#download) · [0.2.6 preview](#source-preview) · [Quick tour](#try-it) · [MITNC-1.1](LICENSE)

**Strelitzia** is a lightweight native editing workstation. Read a paper alongside your notes, run the code behind a figure, and check the results against a spreadsheet in the same window.

## Download

**[Download 0.2.5](https://github.com/VioletStrelitzia/Strelitzia/releases/tag/v0.2.5)** for the current release. For Excel, NumPy or classic MOBI, see the [0.2.6 source preview](#source-preview).

Both editions include Markdown, code and CSV editing, plus e-book and PDF annotation. Choose **Full** for built-in agent trajectories and SSH. Choose **Lite** for local work and add either module later.

| Platform (x64) | Full | Lite | Modules for Lite |
| --- | --- | --- | --- |
| Windows | [Installer](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-windows-x64-setup.exe) · [Portable ZIP](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-windows-x64.zip) | [Installer](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-windows-x64-lite-setup.exe) · [Portable ZIP](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-windows-x64-lite.zip) | [Trajectories](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-windows-x64-lite-trajectory.vmod) · [SSH / SFTP](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-windows-x64-lite-ssh.vmod) |
| Linux | [tar.xz](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-linux-x64.tar.xz) | [tar.xz](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-linux-x64-lite.tar.xz) | [Trajectories](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-linux-x64-lite-trajectory.vmod) · [SSH / SFTP](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-linux-x64-lite-ssh.vmod) |

- **Windows** · Run the installer or extract the entire ZIP and open `Violet.exe`. The packages are unsigned. Testing used Wine. Native Windows validation is pending.
- **Linux** · Extract the archive and run `./violet` from the extracted folder. To register a desktop launcher, run `./install-desktop.sh` there.
- **Lite modules** · Press `Ctrl+Shift+M`. Use the folder button for the module you want and select the `.vmod` built for the same version and platform.
- **Language** · Open Settings with `Ctrl+,` and select English in the first row.

[SHA-256 checksums](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-SHA256SUMS.txt) · [0.2.5 source](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-source.tar.gz) · [Verification record](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-verification.json) · [Brand kit](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-brand.zip)

<details>
<summary>Local toolchains and all ten offline language runners</summary>

Both editions ship the runner definitions. Install a runner with `Ctrl+Shift+M` and make sure its interpreter or compiler is on your `PATH`. For offline transfer, download [all ten runners](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-runners.zip) or an individual file below. In 0.2.5, unzip the bundle before selecting a file in the module panel.

| Runners for Windows and Linux | Local tools |
| --- | --- |
| [Python](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-runner-python.vmod) | Python 3.7+ |
| [JavaScript](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-runner-javascript.vmod) · [TypeScript](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-runner-typescript.vmod) | Node.js, preferably 24+ for TypeScript |
| [C](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-runner-c.vmod) · [C++](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-runner-cpp.vmod) | GCC or Clang |
| [Rust](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-runner-rust.vmod) · [Go](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-runner-go.vmod) · [Java](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-runner-java.vmod) | rustc, Go or JDK 11+, respectively |
| [Bash](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-runner-bash.vmod) · [Ruby](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-runner-ruby.vmod) | Bash or Ruby |

</details>

## Try it

How far should a stem turn between leaves so they share the light? Follow one small experiment in 0.2.5.

1. **Read.** Drag [*The Golden Angle*](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-Golden-angle-en.epub) into the window. Search the book with `Ctrl+F` and press `F3` for the next result.
2. **Calculate.** Review and save [the Python script](docs/example/Spiral/angles-en.py). Open the file and press `Ctrl+F5` to confirm the run. Look for `137.508°` and the coordinates of the first five leaves. Press `Shift+F5` to stop a program. Only run trusted code, since it runs with your permissions.
3. **Annotate.** Open the [two-page PDF](docs/example/Spiral/Spiral-study.pdf). Drag a box around the spiral on the right. Press `Ctrl+Alt+C` to comment, `Ctrl+Enter` to save, and `Ctrl+Alt+Y` to revisit your notes. Annotations stay on your device, separate from the original file.

[![Markdown notes and Python code side by side](docs/brand/spiral-en.png)](docs/example/Spiral/Field-notes.md)

## Source preview

[Build the `main` branch](#build-from-source) to try these **0.2.6** features.

| Task | What to try |
| --- | --- |
| Extract part of a workbook | Choose **Open an example → Excel**. Drag across `A10:E13` on the first sheet. Press `Ctrl+Enter` to edit that range as a four-row, five-column CSV draft. The workbook stays read-only. |
| Inspect scientific data | Open NPY and NPZ arrays or inspect a Parquet schema directly. Previews of Parquet rows, Feather V2 and Arrow IPC use local PyArrow 21+. Legacy XLS previews use xlrd. You choose when to start the Python reader. |
| Take reading notes | Open unencrypted classic MOBI or PalmDOC files. Jump to a chapter or PDF page with `Ctrl+G`, click a highlight to see its comment and export annotations to a Markdown draft. |
| Run and debug | Drop in a module or runner bundle and confirm installation after verification. Check the detected tool, focus standard input with `Ctrl+Alt+Enter`, and click a linked diagnostic to return to the source. |

[Workbook](docs/example/Spiral/Angles.xlsx) · [Grid selection](docs/brand/0.2.6-ui-grid.png) · [PDF annotations](docs/brand/0.2.6-ui-pdf.png) · [Runner panel](docs/brand/0.2.6-ui-run.png) · [E-book comments](docs/brand/0.2.6-ui-book.png)

## What you can work on

| Task | Starting point |
| --- | --- |
| Write in Markdown | Toggle source with `Ctrl+E` and the outline with `Ctrl+Shift+B`. Edit equations, lists, tables, wiki links and Mermaid diagrams in place. |
| Navigate a project | Find files with `Ctrl+P`, open one beside the current document with `Alt+Enter` and look up workspace symbols with `Ctrl+T`. |
| Edit structured files | Edit CSV and TSV cells directly. Expand fields in JSON, TOML and YAML. |
| Review changes | Search filenames and contents with `Ctrl+Shift+F`. Preview replacements with `Ctrl+Shift+H`, choose matches and apply them to buffers. Save when ready. |
| Read agent sessions or work remotely | Use Full or the matching Lite module. Filter events by role or tool. Keep a copy before editing. Press `Ctrl+Alt+O` to connect via SSH. |

[Command palette](docs/brand/f-plus-commands.png) · [Chinese manual](MANUAL.zh-CN.md) · [Settings](docs/settings.example.toml) · [Agent session formats](docs/trajectories.md) · [SSH](docs/ssh.md) · [Changelog](CHANGELOG.md)

## Size and verification

The 0.2.5 executables measure **48.17 / 47.39 MiB** on Linux and **36.93 / 36.28 MiB** on Windows (Full / Lite). These are file sizes. See the [0.2.6 build record](SOURCE.md) and [earlier performance measurements](docs/performance.md). There are no new startup or whole-process memory benchmarks for 0.2.6.

## Build from source

Run these commands at the repository root for Linux Full. You need Rust 1.100+, a C/C++ toolchain, pkg-config, development packages for Fontconfig, XKB, Wayland and XCB, and a working graphics driver.

```sh
cargo build --release --locked -p violet-app
./target/release/violet docs/example/Spiral "docs/example/Spiral/Field-notes.md"
```

[Windows builds](docs/windows.md#从源码构建) · [Lite builds and modules](docs/modules.md#接口和构建) · [Contributing](CONTRIBUTING.md) · [Security](SECURITY.md)

## License

Strelitzia is source-available under [MIT + No Capture (MITNC-1.1)](LICENSE). Read Section 2 for the exclusions. [Third-party software and fonts](THIRD_PARTY_NOTICES.md) retain their own licenses. [Distribution notes](DISTRIBUTION.md) cover historical tags and reissues.

[简体中文 ↑](https://github.com/VioletStrelitzia/Strelitzia#zh-cn) · [Back to English ↑](#english)
