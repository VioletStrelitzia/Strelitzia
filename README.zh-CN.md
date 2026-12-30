<p align="center"><img src="docs/brand/cover.png" width="100%" alt="Strelitzia · 向下扎根，向上生长，飞往群星。"></p>

[在仓库主页阅读](https://github.com/VioletStrelitzia/Strelitzia#zh-cn) · [English](https://github.com/VioletStrelitzia/Strelitzia#english) · [下载 0.2.4](https://github.com/VioletStrelitzia/Strelitzia/releases/tag/v0.2.4) · [使用手册](MANUAL.zh-CN.md) · [版本记录](CHANGELOG.md) · [MITNC-1.1](LICENSE)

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
