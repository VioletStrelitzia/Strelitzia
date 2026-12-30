# Violet · Windows x64

目标系统为 Windows 10 或 11 的 x64 版本，需要支持 Direct3D 11 的图形驱动。此版本尚未进行代码签名，Windows 可能提示发布者未知。当前验证环境是 Linux 上的 Wine 10。

## 选择发行包

两个包位于项目的 `dist` 目录，主程序相同。选择其中一个即可。

| 文件 | 使用方式 |
| --- | --- |
| `Violet-0.1.2-windows-x64.zip` | 解压整个压缩包，双击 `Violet\Violet.exe`。`Examples` 随附八个示例，适合先试用。 |
| `Violet-0.1.2-windows-x64-setup.exe` | 安装到 `%LOCALAPPDATA%\Programs\Violet`，从开始菜单启动。可勾选桌面快捷方式和安装后启动。 |
| `Violet-0.1.2-windows-x64-SHA256SUMS.txt` | 对照两个发行文件的 SHA-256。 |

安装只面向当前用户，不要求管理员权限，不修改默认文件关联。更新前先保存并退出 Violet，再运行新安装包。可从 Windows 的“已安装的应用”中卸载。ZIP 版退出后可自行移除解压目录，请先移出存放在里面的个人文件。

两版共用 `%APPDATA%\Violet\settings.toml` 和 `%LOCALAPPDATA%\Violet\State`。后者包含明文恢复草稿。卸载保留这两个位置。编辑含有隐私信息的轨迹时，请使用副本并妥善保管恢复稿。

在下载目录的 PowerShell 里计算所选包的散列值，与清单里对应的一行核对。

```powershell
Get-FileHash .\Violet-0.1.2-windows-x64.zip -Algorithm SHA256
Get-FileHash .\Violet-0.1.2-windows-x64-setup.exe -Algorithm SHA256
```

## 上手

按 `Ctrl+O` 打开文件，按 `Ctrl+Shift+O` 打开文件夹。也可以拖入文件或文件夹。`Ctrl+E` 切换源码，`Ctrl+Shift+E` 切换阅读模式，`Alt+Z` 切换软换行。更完整的快捷键见[项目说明](../README.md#阅读和编辑)。

- 用 `Examples\typography.md` 查看中文段落中的行内公式、矩阵和上下标。中文字体、数学排版和 Mermaid 图表都内置在程序里。
- 用 `Examples\conversation.jsonl` 试读合成对话。可用 `Ctrl+Shift+T` 选择轨迹结构。内置 Zstandard 支持 `.jsonl.zst` 等压缩轨迹，编辑后请另存为未压缩文本。
- Git 面板需要可在命令行调用的 Git。远程目录使用 OpenSSH 客户端，需预先配置非交互认证和主机校验。
- 本地 PDF 预览调用 Windows 系统组件。Wine 缺少该组件，已验证不可用时的提示，实际渲染仍待 Windows 真机确认。独立的 `.tex` 文档需先在外部编译，再按 `Ctrl+Alt+B` 打开旁边的同名 PDF。Windows 版暂不支持内置 TeX 编译和 SyncTeX。

打开单个本地文件时，读取与窗口初始化同时进行。0.1.2 加快了 UTF-8 校验。文件损坏或含有零字节时，Violet 仍以只读方式打开。

本地文件写入期间可以继续编辑和保存。多次按 `Ctrl+S` 时，Violet 会在前一次保存成功后写入最后一次按键时的内容。后续输入仍需手动保存。外部修改会触发重新核对，未保存的内容留在窗口里。

下图是 Windows 版在 Wine 中打开[合成轨迹](traces/trajectory.json)的实际窗口。另见[中文与公式排版](windows-0.1.2-formulas.png)。

![Violet 0.1.2 轨迹阅读](windows-0.1.2-trajectory.png)

### Windows 包验证

0.1.2 的主程序 SHA-256 前八位为 `e30c19f6`。安装后的程序与 ZIP 内的程序逐字节相同。Wine 下通过 126 项常规测试和两项补测。另在全新环境下验证了安装、重装、卸载、八份示例、10 万条轨迹的末条编辑与撤销，以及 64 KiB 边界之后出现坏字节和零字节时的只读保护。

从 0.1.1 升级到 0.1.2 再卸载，测试笔记、偏好和恢复稿的 SHA-256 保持不变。两版交替编辑同一份 Markdown 的独立副本，各完成 8 次保存、撤销、再次保存和关闭，16 次均正常退出。

下表为同一 Wine 10 环境下的合成轨迹测试，单位为毫秒。每个文件每版先预热一次，再交替测八次，取中位数。[验证记录](measurements/2026-12-29-windows-x64-0.1.2.json)包含发行包摘要、测试环境和每次读数。

| 输入 | 读取 0.1.1 → 0.1.2 | 首屏 0.1.1 → 0.1.2 | 跳到末条 0.1.1 → 0.1.2 |
| --- | ---: | ---: | ---: |
| 4 万条 Codex 结构 JSONL | 15.06 → 15.38 | 630.01 → 631.75 | 20.24 → 19.43 |
| 6 万条消息数组 JSON | 13.65 → 12.34 | 644.15 → 617.00 | 20.95 → 19.71 |
| 2.4 万条含较长工具输出的 JSONL | 36.75 → 35.66 | 641.14 → 617.33 | 21.37 → 20.95 |
| 10 万条 JSONL，约 109 MiB | 101.38 → 85.83 | 680.21 → 677.46 | 20.95 → 21.38 |

读取时间包含排队、读盘、校验、构造文本和检查恢复稿。首屏从启动 Wine 进程计至首次绘制完整事件列表。两段工作与开窗有重叠。最大样本的读取缩短了约 16 ms，首屏仅缩短约 3 ms。四份样本的跳转中位数变化均在 1.3 ms 以内。兼容层、虚拟桌面和软件图形驱动都会影响这些数字，仍需在真实 Windows 系统上测量。

### 0.1.1 对照存档

测试中从 0.1.0 升级再卸载，测试笔记、配置和恢复稿均逐字节保留。另在 10 万条消息的样本中编辑末条并撤销，保存结果与原始文件一致。参见 [0.1.0 验证记录](measurements/2026-12-28-windows-x64.json)。

0.1.1 的主程序为 x86-64 图形应用，SHA-256 前八位为 `d61d3166`。安装版与 ZIP 内的主程序已逐字节核对。Wine 10 环境下通过 120 项常规测试及行号反查、101 MiB 轨迹读写两项补测。两项需要本地 SFTP 测试服务的用例在 Linux 上验证。

首次全流程测试中，Markdown 保存与撤销的文件核对成功，但关闭窗口时退出检查失败。旧测试没有记录具体退出码，无法确定原因。补充诊断信息后，两次全新环境完整验收通过，另用 0.1.0 与 0.1.1 交替重复编辑、保存、撤销和关闭各 8 次，均未复现。

以下为同一 Wine 环境中的合成轨迹测试。每种输入、每个版本共 12 次计时，分两组，各预热一次，交替启动。首屏计至窗口首次报告全部事件数，跳转计至按下 `Ctrl+End` 后报告选中最后一条。单位为毫秒，表中为中位数。窗口由 Xvfb 和软件图形驱动呈现。详细条件和逐轮结果见[验证记录](measurements/2026-12-29-windows-x64.json)。

| 输入 | 事件数 | 首屏 0.1.0 → 0.1.1 | 跳到末条 0.1.0 → 0.1.1 |
| --- | ---: | ---: | ---: |
| Codex 结构 JSONL | 40,000 | 646.06 → 613.34 | 18.59 → 18.19 |
| 消息数组 JSON | 60,000 | 652.19 → 592.33 | 15.97 → 17.85 |
| 含较长工具输出的 JSONL | 24,000 | 708.70 → 675.45 | 17.70 → 18.68 |

三份样本的首屏中位数均有下降，后两项跳转中位数上升。批次间波动较大，Windows 真机的性能、显示缩放、输入法和 PDF 预览仍需单独验证。

下图为 0.1.0 ZIP 版在 Wine 中的实际窗口。另见[暗色主题截图](windows-dark.png)。

![中文文档与公式](windows.png)

## 从源码构建

使用 Rust 1.100 或更高版本、Python 3.12+、Git 和 NSIS 3。`makensis` 需要在 PATH 中。使用[构建入口](../tools/windows/build.py)以便校验 Cargo 锁定的 GPUI 依赖并在目标目录应用 Windows 平台补丁。不会直接修改 Cargo 注册表或 Linux 构建配置。加 `--offline` 可在依赖已缓存的环境构建。默认输出到 `dist`，用 `--out` 选择其他目录。

**Windows 原生构建**可使用 Visual Studio C++ 工具和带 `fxc.exe` 的 Windows SDK。在 x64 开发者命令行运行下列命令。此 MSVC 路径尚未在本次交付中实测。

```powershell
rustup target add x86_64-pc-windows-msvc
python -B tools/windows/build.py --target x86_64-pc-windows-msvc --tests --package
```

**本次使用 Linux 交叉构建**，需要 MinGW-w64 的 x64 C/C++ 工具、资源编译器和 Rust Windows GNU 目标。`GPUI_SHADERS_DIR` 指向同版本 `gpui_renderer_d3d11` 的 16 个已编译着色器。可使用 Windows 构建的 `OUT_DIR`，也可按下列 PowerShell 示例用 Windows SDK 编译。输入文件取自锁定版本的 `src/shaders.hlsl`，命令在其所在目录执行。

```powershell
New-Item -ItemType Directory -Force shaders | Out-Null
foreach ($m in 'quad','opaque_quad','shadow','path_tile','underline','monochrome_sprite','subpixel_sprite','polychrome_sprite') {
    fxc /nologo /T vs_4_1 /E "$($m)_vertex" /Fo "shaders\$($m)_vs.cso" /O3 shaders.hlsl
    if ($LASTEXITCODE) { throw "Failed to compile $m vertex" }
    fxc /nologo /T ps_4_1 /E "$($m)_fragment" /Fo "shaders\$($m)_ps.cso" /O3 shaders.hlsl
    if ($LASTEXITCODE) { throw "Failed to compile $m fragment" }
}
```

将 `shaders` 目录放在构建机上并从项目根目录执行以下命令。交叉构建中的 `--tests` 仅生成测试程序。打包前会核对可执行文件架构、图形子系统、字体、DPI 清单和实际嵌入的着色器字节码。

```sh
rustup target add x86_64-pc-windows-gnu
export GPUI_SHADERS_DIR=/path/to/shaders
export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=x86_64-w64-mingw32-gcc
python3 -B tools/windows/build.py --target x86_64-pc-windows-gnu --tests --package
sh tools/smoke windows
```

最后一条命令使用 Wine、Xvfb、D-Bus 和 xdotool，在独立用户目录内校验包、安装与重装、输入、保存、撤销、渲染图表和卸载。还会生成 10 万条消息的合成轨迹，跳到末条，在阅读视图中编辑，并核对保存与撤销结果。可用 `sh tools/smoke windows /path/to/dist` 指定其他发行目录。兼容层下的测试耗时不能作为 Windows 真机启动与内存指标。
