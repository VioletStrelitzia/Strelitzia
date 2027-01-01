<a name="zh-cn"></a>

<p align="center"><img src="docs/brand/cover.png" width="100%" alt="Strelitzia · 向下扎根，向上生长，飞往群星。"></p>

**简体中文** · [English](#english) · [下载 0.2.7](#下载) · [新功能截图](#新功能) · [上手示例](#从一片叶子开始) · [`y/` 花与飞鸟](#花与飞鸟) · [使用手册](MANUAL.zh-CN.md) · [技术手册](#技术手册) · [更新记录](CHANGELOG.md) · [MITNC-1.1](LICENSE)

**Strelitzia（鹤望兰）** 是一款轻量的原生编辑工作站。把笔记和代码并排打开，运行脚本核对表格里的数字，再回到论文里给那张图写一条批注。

## 下载

**[0.2.7 · 图标更新（r2）](https://github.com/VioletStrelitzia/Strelitzia/releases/tag/v0.2.7)**　保留 PDF 连续阅读，更新飞鹤图标和紧凑标题栏。请选择文件名带 `-r2-` 的附件，程序版本仍是 0.2.7。

两版都能写 Markdown、运行代码、查阅表格和批注电子书与 PDF。想直接阅读 Agent 轨迹或连接 SSH，选 **Full**。只在本地工作可以选 **Lite**，以后按需安装右栏的模块。

| 系统（x64） | Full | Lite | Lite 专用模块 |
| --- | --- | --- | --- |
| Windows | [安装版](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.7/Strelitzia-0.2.7-r2-windows-x64-setup.exe) · [便携 ZIP](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.7/Strelitzia-0.2.7-r2-windows-x64.zip) | [安装版](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.7/Strelitzia-0.2.7-r2-windows-x64-lite-setup.exe) · [便携 ZIP](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.7/Strelitzia-0.2.7-r2-windows-x64-lite.zip) | [轨迹](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.7/Strelitzia-0.2.7-r2-windows-x64-lite-trajectory.vmod) · [SSH / SFTP](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.7/Strelitzia-0.2.7-r2-windows-x64-lite-ssh.vmod) |
| Linux | [tar.xz](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.7/Strelitzia-0.2.7-r2-linux-x64.tar.xz) | [tar.xz](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.7/Strelitzia-0.2.7-r2-linux-x64-lite.tar.xz) | [轨迹](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.7/Strelitzia-0.2.7-r2-linux-x64-lite-trajectory.vmod) · [SSH / SFTP](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.7/Strelitzia-0.2.7-r2-linux-x64-lite-ssh.vmod) |

- **Windows**　运行安装程序，或完整解压 ZIP 后打开 `Violet.exe`。安装包尚未签名。已在 Wine 下检查，仍待 Windows 真机验证。[Windows 说明](docs/windows.md)
- **Linux**　解压后在包内运行 `./violet`。需要桌面入口时，在同一目录运行 `./install-desktop.sh`。
- **升级 Lite**　已安装的官方 0.2.7 SSH 和轨迹模块可以继续使用。首次安装请把对应平台的模块拖进窗口。[安装步骤](docs/modules.md#安装和切换轨迹与-ssh)
- **运行代码**　按 `Ctrl+Shift+M` 启用语言。两版均自带运行配置，解释器或编译器需另装。[下载十种语言的离线合集](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.7/Strelitzia-0.2.7-r2-runners.zip)

[校验清单](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.7/Strelitzia-0.2.7-r2-SHA256SUMS.txt) · [源码](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.7/Strelitzia-0.2.7-r2-source.tar.gz) · [验证记录](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.7/Strelitzia-0.2.7-r2-verification.json) · [0.2.7 r2 品牌资源及截图](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.7/Strelitzia-0.2.7-r2-brand.zip)

<details>
<summary>运行代码所需的工具和 10 个离线语言模块</summary>

将所需工具加入 `PATH`，在模块页检查识别结果。也可以拖入下面的单个 `.vmod` 或完整的 `runners.zip`。选择「补齐语言模块」会保留已经主动停用的语言。

| 语言模块（Windows 与 Linux 通用） | 本机工具 |
| --- | --- |
| [Python](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.7/Strelitzia-0.2.7-r2-runner-python.vmod) | Python 3.7+ |
| [JavaScript](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.7/Strelitzia-0.2.7-r2-runner-javascript.vmod) · [TypeScript](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.7/Strelitzia-0.2.7-r2-runner-typescript.vmod) | Node.js，TypeScript 建议使用 Node.js 24+ |
| [C](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.7/Strelitzia-0.2.7-r2-runner-c.vmod) · [C++](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.7/Strelitzia-0.2.7-r2-runner-cpp.vmod) | GCC 或 Clang |
| [Rust](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.7/Strelitzia-0.2.7-r2-runner-rust.vmod) · [Go](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.7/Strelitzia-0.2.7-r2-runner-go.vmod) · [Java](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.7/Strelitzia-0.2.7-r2-runner-java.vmod) | 分别使用 rustc、Go、JDK 11+ |
| [Bash](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.7/Strelitzia-0.2.7-r2-runner-bash.vmod) · [Ruby](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.7/Strelitzia-0.2.7-r2-runner-ruby.vmod) | 分别使用 Bash、Ruby |

[支持的扩展名、运行限制与排错](docs/modules.md#按语言运行代码)

</details>

## 新功能

**把上一页的图和下一页的解释放在一起。** 打开[两页示例 PDF](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.7/Strelitzia-0.2.7-r2-Spiral-study.pdf)，向下滚到「Near neighbours」，上方仍能看到两种转角的对照图。点击页码旁的「连续滚动」可切回单页，下次打开会沿用你的选择。

[![深色主题下的 PDF 连续阅读，第一页的两种转角和第二页的解释同时可见](docs/brand/0.2.7-ui-flow.png)](docs/brand/0.2.7-ui-flow.png)

用 `PageUp`、`PageDown` 或空格按屏阅读，用 `←`、`→` 逐页跳转。两页都能直接框选和写批注，每次选区限于一页。[阅读与批注指南](docs/reading.md)

### 工作表、电子书与代码

- **工作表与科学数据**　直接浏览 XLSX、XLSM、ODS、NPY、NPZ 和 Parquet 字段结构。按 `Ctrl+Shift+J` 切换工作表或数组。通过本机 PyArrow 21+ 可预览 Parquet 数据、Feather V2 和 Arrow IPC，旧 XLS 使用 xlrd。[格式与上限](docs/data-views.md)
- **电子书与 PDF**　支持未加密的传统 MOBI 和 PalmDOC。按 `Ctrl+G` 跳到章节或页码，点击高亮读取完整评论。在批注栏底部导出 Markdown 草稿，手动另存。[阅读与备份](docs/reading.md)
- **代码运行**　运行前查看本机工具，程序等待输入时按 `Ctrl+Alt+Enter` 聚焦输入行。点击带箭头的报错行回到源码。文件未变时可直接重新运行。[运行指南](docs/modules.md#按语言运行代码)

<table>
  <tr>
    <td width="50%"><a href="docs/brand/0.2.6-ui-grid.png"><img src="docs/brand/0.2.6-ui-grid.png" width="100%" alt="在 Excel 工作簿中拖选 A10 到 E13，底栏显示 4 行 5 列"></a></td>
    <td width="50%"><a href="docs/brand/0.2.6-ui-pdf.png"><img src="docs/brand/0.2.6-ui-pdf.png" width="100%" alt="框选螺旋图并在右侧查看评论，标题整行高亮"></a></td>
  </tr>
  <tr>
    <td align="center">工作表选区 → CSV 草稿 · <kbd>Ctrl+Enter</kbd></td>
    <td align="center">PDF 图文批注 · <kbd>Ctrl+Alt+C</kbd></td>
  </tr>
  <tr>
    <td width="50%"><a href="docs/brand/0.2.6-ui-run.png"><img src="docs/brand/0.2.6-ui-run.png" width="100%" alt="在模块面板中确认 Python 环境，查看五片叶子的坐标"></a></td>
    <td width="50%"><a href="docs/brand/0.2.6-ui-book.png"><img src="docs/brand/0.2.6-ui-book.png" width="100%" alt="在《飞往群星》中高亮原文并查看评论，底部可导出 Markdown"></a></td>
  </tr>
  <tr>
    <td align="center">检查工具，运行代码 · <kbd>Ctrl+F5</kbd></td>
    <td align="center">打开批注栏，导出笔记 · <kbd>Ctrl+Alt+Y</kbd></td>
  </tr>
</table>

## 从一片叶子开始

把相邻两片叶子的夹角从 120° 改到 137.508°，排列会发生什么变化？首页「打开示例」里有这次实验的书、工作簿和 PDF，下面也可以单独下载。

1. **读一章。** 打开[《叶片之间的黄金角》](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.7/Strelitzia-0.2.7-r2-Golden-angle-zh-CN.epub)，按 `Ctrl+F` 搜「角度」，用 `F3` 跳到下一处。
2. **取数据。** 在 [Excel 工作簿](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.7/Strelitzia-0.2.7-r2-Angles.xlsx)第一张表拖选 `A10:E13`，按 `Ctrl+Enter` 得到 4 行 5 列的 CSV 草稿。原工作簿保持只读。
3. **算一遍。** 查看并保存[黄金角脚本](docs/example/Spiral/angles.py)，按 `Ctrl+F5` 确认运行。输出包含 `137.508°` 和前五片叶子的坐标。`Shift+F5` 可停止程序。代码以当前用户权限运行，请只运行可信文件。
4. **对照插图。** 打开[两页 PDF](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.7/Strelitzia-0.2.7-r2-Spiral-study.pdf)，框选右边的螺旋图，按 `Ctrl+Alt+C` 写评论，`Ctrl+Enter` 保存。按 `Ctrl+Alt+Y` 查看批注，选择「导出为 Markdown」。

[![黄金角实验的 Markdown 笔记和 Python 源码并排显示](docs/brand/spiral-zh.png)](docs/example/Spiral/观察笔记.md)

## 工作区里的几种文件

| 工作 | 常用入口 |
| --- | --- |
| [Markdown 写作](MANUAL.zh-CN.md#阅读和编辑) | `Ctrl+E` 切换源码与原位编辑，`Ctrl+Shift+B` 查看大纲。支持公式、任务列表、表格、双链与 Mermaid。 |
| [代码导航](MANUAL.zh-CN.md#轻量代码编辑) | `Ctrl+P` 找文件，`Alt+Enter` 在另一栏打开，`Ctrl+T` 查找工作区符号。 |
| [结构化数据](docs/data-views.md) | 直接编辑 CSV、TSV，在 JSON、TOML、YAML 中展开字段。 |
| [工作区与 Git](docs/workspace.md) | `Ctrl+Shift+F` 搜索文件名和正文，`Ctrl+Shift+H` 预览替换，勾选后应用到缓冲区，手动保存。 |
| [Agent 轨迹](docs/trajectories.md)与 [SSH](docs/ssh.md) | 用 Full 或装有对应模块的 Lite。按角色和工具查阅轨迹，编辑前保留副本。`Ctrl+Alt+O` 打开远程连接。 |

## 花与飞鸟

鹤望兰扎根在地上，花却像一只正要起飞的鸟。**K1-A 飞鹤**用折纸的明暗留住这一瞬，**B3+ 简标**用两笔画出同一只鸟。

[![K1-A 飞鹤与 B3+ 简标的拆解图。橙色三瓣写成 y，蓝色鸟身写成正斜杠，两笔合成 y/](docs/brand/anatomy.png)](docs/brand/anatomy.png)

顺着橙色的三个尖端，可以写出一个小写的 **`y`**。它们既是花瓣，也是鸟背上舒展的羽翼。从蓝色的尾端向右上方看，躯干延伸到微微上翘的鸟喙，画出一道 **`/`**。把两笔合起来，就有了能用键盘敲出来的标志 **`y/`**。在纯文本里，我们用 `y/ Strelitzia` 署名。

缩窄窗口，[B3+](assets/brand/strelitzia-b3-dark.svg) 就会出现在标题栏，欢迎页中央仍是 [K1-A](assets/brand/strelitzia.svg)。两款标志的上喙都向上挑了约 13°。

彩色时先看见花，去掉折痕和明暗，飞鹤的剪影就显了出来。[墨黑](assets/brand/strelitzia-papercut.svg)和[反白](assets/brand/strelitzia-papercut-white.svg)两稿留作单色印刷与署名，默认图标保持彩色。

![同一只 K1-A 飞鹤的彩色、剪纸和反白稿](docs/brand/paper-crane.png)

[双标与字标](docs/brand/dual-marks.png) · [羽翼与鸟喙的设计取舍](docs/brand/identity.md) · [深色窗口](docs/brand/dual-marks-dark.png) · [浅色窗口](docs/brand/dual-marks-light.png)

## 体积与验证

0.2.7 r2 主程序大小（Full / Lite）为 Linux **48.70 / 47.93 MiB**、Windows **37.57 / 36.93 MiB**。数值为解压后的文件大小。本版未重新测量启动耗时或整进程内存。

[各版本与模块大小](docs/modules.md#发行包大小) · [实际操作记录](docs/experience.md) · [历史性能测量](docs/performance.md)

## 技术手册

[系统架构](docs/architecture.md) · [技术专题](docs/README.md) · [Markdown 内核](docs/README.md#文档内核) · [研究地图](docs/research/README.md) · [开发与验证](docs/engineering/development.md) · [离线实验台](docs/performance/README.md)

**Markdown 开发版**　从 main 构建的 Full 和 Lite 统一使用 Strelitzia 自研解析器。大于 20 MiB、最大 100 MiB 的本地笔记支持按视口阅读与编辑。开发版的会话和恢复稿与正式版分开，手动保存仍会写入打开的文件。[从按键到可见像素](docs/research/text-editing.md#六解析只用-01-ms为什么敲字还要等一帧) · [兼容性检查](docs/research/markdown-validation.md#从活的第二套程序到冻结的逐例基线)

**开发版预览**　把书和笔记放在两栏。选中原文或批注，按 `Ctrl+Alt+U` 插入摘录和来源。点开链接可以回到原书。没有可编辑笔记时会创建草稿。[操作与书库映射](docs/reading.md#在笔记和原书间跳转)

![左侧高亮 PDF，右侧 Markdown 保留引用和评论](docs/brand/reading-quote.png)

以上是 main 分支的新能力。页面上方的下载仍为 0.2.7 r2。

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

[简体中文](https://github.com/VioletStrelitzia/Strelitzia#zh-cn) · **English** · [Download 0.2.7](#download) · [Screenshots](#highlights) · [Quick tour](#try-it) · [Engineering](#engineering) · [`y/` Flower and flight](#flower-and-flight) · [MITNC-1.1](LICENSE)

**Strelitzia** is a lightweight native editing workstation. Read a paper alongside your notes, run the code behind a figure, and check the results against a spreadsheet in the same window.

## Download

**[Strelitzia 0.2.7 · r2](https://github.com/VioletStrelitzia/Strelitzia/releases/tag/v0.2.7)** keeps continuous PDF scrolling and introduces the new crane and compact title bar marks. Choose files containing `-r2-`. The app version stays at 0.2.7.

Both editions include Markdown, code execution, spreadsheets and reading annotations. Choose **Full** for built-in agent trajectories and SSH. Choose **Lite** for local work and add either module later.

| Platform (x64) | Full | Lite | Modules for Lite |
| --- | --- | --- | --- |
| Windows | [Installer](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.7/Strelitzia-0.2.7-r2-windows-x64-setup.exe) · [Portable ZIP](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.7/Strelitzia-0.2.7-r2-windows-x64.zip) | [Installer](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.7/Strelitzia-0.2.7-r2-windows-x64-lite-setup.exe) · [Portable ZIP](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.7/Strelitzia-0.2.7-r2-windows-x64-lite.zip) | [Trajectories](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.7/Strelitzia-0.2.7-r2-windows-x64-lite-trajectory.vmod) · [SSH / SFTP](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.7/Strelitzia-0.2.7-r2-windows-x64-lite-ssh.vmod) |
| Linux | [tar.xz](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.7/Strelitzia-0.2.7-r2-linux-x64.tar.xz) | [tar.xz](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.7/Strelitzia-0.2.7-r2-linux-x64-lite.tar.xz) | [Trajectories](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.7/Strelitzia-0.2.7-r2-linux-x64-lite-trajectory.vmod) · [SSH / SFTP](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.7/Strelitzia-0.2.7-r2-linux-x64-lite-ssh.vmod) |

- **Windows** · Run the installer or extract the entire ZIP and open `Violet.exe`. The packages are unsigned. Testing used Wine. Native Windows validation is pending.
- **Linux** · Extract the archive and run `./violet` from the extracted folder. To register a desktop launcher, run `./install-desktop.sh` there.
- **Upgrading Lite** · Existing official 0.2.7 SSH and trajectory modules still work. To add one, drop the file for your platform into the window.
- **Run code** · Enable languages with `Ctrl+Shift+M`. Both editions include runner definitions. Supply your own interpreter or compiler. [Download all ten runners](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.7/Strelitzia-0.2.7-r2-runners.zip).
- **Language** · Open Settings with `Ctrl+,` and select English in the first row.

[SHA-256 checksums](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.7/Strelitzia-0.2.7-r2-SHA256SUMS.txt) · [Source](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.7/Strelitzia-0.2.7-r2-source.tar.gz) · [Verification record](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.7/Strelitzia-0.2.7-r2-verification.json) · [0.2.7 r2 brand kit and screenshots](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.7/Strelitzia-0.2.7-r2-brand.zip)

<details>
<summary>Local toolchains and all ten offline language runners</summary>

Add your tools to `PATH`, then check the module panel. You can also drop a single `.vmod` or the complete `runners.zip` into the window. **Install missing** leaves disabled modules alone.

| Runners for Windows and Linux | Local tools |
| --- | --- |
| [Python](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.7/Strelitzia-0.2.7-r2-runner-python.vmod) | Python 3.7+ |
| [JavaScript](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.7/Strelitzia-0.2.7-r2-runner-javascript.vmod) · [TypeScript](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.7/Strelitzia-0.2.7-r2-runner-typescript.vmod) | Node.js, preferably 24+ for TypeScript |
| [C](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.7/Strelitzia-0.2.7-r2-runner-c.vmod) · [C++](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.7/Strelitzia-0.2.7-r2-runner-cpp.vmod) | GCC or Clang |
| [Rust](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.7/Strelitzia-0.2.7-r2-runner-rust.vmod) · [Go](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.7/Strelitzia-0.2.7-r2-runner-go.vmod) · [Java](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.7/Strelitzia-0.2.7-r2-runner-java.vmod) | rustc, Go or JDK 11+, respectively |
| [Bash](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.7/Strelitzia-0.2.7-r2-runner-bash.vmod) · [Ruby](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.7/Strelitzia-0.2.7-r2-runner-ruby.vmod) | Bash or Ruby |

</details>

## Highlights

**Keep the diagram in sight as you read the next page.** Open the [two-page sample PDF](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.7/Strelitzia-0.2.7-r2-Spiral-study.pdf) and scroll to “Near neighbours”. The two angles on the first page stay in view above the explanation. Toggle **Continuous scrolling** beside the page number to switch back to single pages. Strelitzia remembers your choice.

[![Continuous scrolling in the light theme, with the angle comparison above the next page’s explanation](docs/brand/0.2.7-ui-flow-en.png)](docs/brand/0.2.7-ui-flow-en.png)

Use `PageUp`, `PageDown` or Space to move by screen and `←` or `→` to turn a whole page. Select text or mark an area on either visible page. Each selection stays on one page.

### Workbooks, books and code

- **Spreadsheets and scientific data** · Open XLSX, XLSM, ODS, NPY and NPZ, or inspect a Parquet schema. Press `Ctrl+Shift+J` to switch sheets or arrays. Optional row previews use local PyArrow 21+ for Parquet, Feather V2 and Arrow IPC, or xlrd for legacy XLS.
- **E-books and PDFs** · Read unencrypted classic MOBI and PalmDOC. Jump to a chapter or page with `Ctrl+G`. Click a highlight to see its comment. Open Annotations and choose **Export to Markdown** to create an editable draft.
- **Code execution** · Check the detected tool before running. Press `Ctrl+Alt+Enter` to focus standard input, follow a linked diagnostic back to its source line, or rerun an unchanged file.

<table>
  <tr>
    <td width="50%"><a href="docs/brand/0.2.6-ui-grid-en.png"><img src="docs/brand/0.2.6-ui-grid-en.png" width="100%" alt="A range of cells selected on the second sheet of Angles.xlsx"></a></td>
    <td width="50%"><a href="docs/brand/0.2.6-ui-pdf-en.png"><img src="docs/brand/0.2.6-ui-pdf-en.png" width="100%" alt="An annotated spiral and a highlighted title on a PDF page"></a></td>
  </tr>
  <tr>
    <td align="center">Edit the selection as CSV · <kbd>Ctrl+Enter</kbd></td>
    <td align="center">Comment on text or figures · <kbd>Ctrl+Alt+C</kbd></td>
  </tr>
  <tr>
    <td width="50%"><a href="docs/brand/0.2.6-ui-run-en.png"><img src="docs/brand/0.2.6-ui-run-en.png" width="100%" alt="Local tools beside Python code and the coordinates of five leaves"></a></td>
    <td width="50%"><a href="docs/brand/0.2.6-ui-book-en.png"><img src="docs/brand/0.2.6-ui-book-en.png" width="100%" alt="A highlighted passage and the Export to Markdown action in the sidebar"></a></td>
  </tr>
  <tr>
    <td align="center">Check tools and run code · <kbd>Ctrl+F5</kbd></td>
    <td align="center">Open annotations for export · <kbd>Ctrl+Alt+Y</kbd></td>
  </tr>
</table>

## Try it

What changes when the angle between leaves shifts from 120° to 137.508°? Find the book, workbook and PDF under **Open an example**, or download them below.

1. **Read.** Search [*The Golden Angle*](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.7/Strelitzia-0.2.7-r2-Golden-angle-en.epub) with `Ctrl+F`. Press `F3` for the next match.
2. **Check a value.** In the [Excel workbook](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.7/Strelitzia-0.2.7-r2-Angles.xlsx), switch to the **Golden angle** sheet. Press `Ctrl+G` and enter `C4` to see `275.016` and its formula. Drag across cells and press `Ctrl+Enter` to edit a CSV copy. The workbook stays read-only.
3. **Calculate.** Review and save [the Python script](docs/example/Spiral/angles-en.py), then press `Ctrl+F5` to confirm the run. Look for the golden angle and the coordinates of five leaves. `Shift+F5` stops a program. Run only trusted code, since it runs with your permissions.
4. **Annotate.** Drag a box around the spiral on the right in the [two-page PDF](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.7/Strelitzia-0.2.7-r2-Spiral-study.pdf). Press `Ctrl+Alt+C` to comment, `Ctrl+Enter` to save and `Ctrl+Alt+Y` to open your annotations. Notes stay on your device, separate from the PDF.

[![Markdown notes and Python code side by side](docs/brand/spiral-en.png)](docs/example/Spiral/Field-notes.md)

## What you can work on

| Task | Starting point |
| --- | --- |
| Write in Markdown | Toggle source with `Ctrl+E` and the outline with `Ctrl+Shift+B`. Edit equations, lists, tables, wiki links and Mermaid diagrams in place. |
| Navigate a project | Find files with `Ctrl+P`, open one beside the current document with `Alt+Enter` and look up workspace symbols with `Ctrl+T`. |
| Edit structured files | Edit CSV and TSV cells directly. Expand fields in JSON, TOML and YAML. |
| Review changes | Search filenames and contents with `Ctrl+Shift+F`. Preview replacements with `Ctrl+Shift+H`, choose matches and apply them to buffers. Save when ready. |
| Read agent sessions or work remotely | Use Full or the matching Lite module. Filter events by role or tool. Keep a copy before editing. Press `Ctrl+Alt+O` to connect via SSH. |

[Command palette](docs/brand/f-plus-commands.png) · [Chinese manual](MANUAL.zh-CN.md) · [Settings](docs/settings.example.toml) · [Agent session formats](docs/trajectories.md) · [SSH](docs/ssh.md) · [Changelog](CHANGELOG.md)

## Flower and flight

The bird-of-paradise plant is rooted in the ground, yet its flower looks poised for takeoff. **K1-A** captures that moment in folds of paper. **B3+** draws the same bird in two strokes.

[![The K1-A and B3+ marks broken down into orange petals, a blue bird’s body and the two characters y/](docs/brand/anatomy.png)](docs/brand/anatomy.png)

Trace the three orange petals and you’ll find a lowercase **`y`**. They double as feathers on the bird’s back. Follow the blue line from the tail to the upturned beak and you get a forward slash **`/`**. Put them together and you have a mark you can type, **`y/`**. In plain text we sign our name `y/ Strelitzia`.

Narrow the window to see [B3+](assets/brand/strelitzia-b3-dark.svg) in the title bar and [K1-A](assets/brand/strelitzia.svg) on the welcome screen. Both beaks point upward at about 13°.

In color, the flower catches the eye. In silhouette, a paper crane emerges. The [ink](assets/brand/strelitzia-papercut.svg) and [white](assets/brand/strelitzia-papercut-white.svg) SVGs are for one-color use. The app keeps the color artwork.

![K1-A in color, ink and white](docs/brand/paper-crane.png)

[Both marks with the wordmark](docs/brand/dual-marks.png) · [Design notes](docs/brand/identity.md#flower-and-flight) · [Dark window](docs/brand/dual-marks-dark.png) · [Light window](docs/brand/dual-marks-light.png)

## Size and verification

The 0.2.7 r2 executables measure **48.70 / 47.93 MiB** on Linux and **37.57 / 36.93 MiB** on Windows (Full / Lite). These are file sizes. This release has no new startup or whole-process memory benchmarks.

[Build record](SOURCE.md) · [Verification results](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.7/Strelitzia-0.2.7-r2-verification.json) · [Earlier measurements](docs/performance.md)

## Engineering

[Architecture and quick checks](docs/engineering/english.md) · [Technical essays](docs/README.md) · [Research atlas](docs/research/README.md) · [Offline experiments](docs/performance/README.md)

**Markdown development builds**　Full and Lite builds from main now use Strelitzia’s own Markdown parser exclusively. Local notes over 20 MiB and up to 100 MiB use viewport-based rich editing. Development sessions and drafts stay separate from installed releases. Saving still writes to the file you opened. [What happens between a keypress and a visible frame](docs/engineering/english.md#from-an-edit-to-a-visible-frame)

**Preview from main**　Keep a book beside a Markdown note. Select a passage or annotation, then press **Ctrl+Alt+U** to insert a quotation and a link. Strelitzia creates an unsaved draft if needed. Follow the link to return to the source. The downloads above still point to 0.2.7 r2.

![EPUB chapter and a portable Markdown citation side by side](docs/brand/epub-quote.png)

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
