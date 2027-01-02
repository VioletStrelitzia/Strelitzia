# Strelitzia · Windows x64

> 0.2.7 使用 MITNC-1.1。选择 0.1.0 至 0.2.4 的历史发行物时，文件名中含 `-MITNC-1.1-` 的包使用新许可，原标签与原包保留原许可。详见[发行说明](../DISTRIBUTION.md)。

目标系统为 Windows 10 或 11 的 x64 版本，需要支持 Direct3D 11 的图形驱动。此版本尚未进行代码签名，Windows 可能提示发布者未知。保留 `Violet.exe` 和旧版安装位置，显示名称和快捷方式使用 Strelitzia。Windows 真机兼容性仍需另行确认。

> 公开下载校验请用 [GitHub Release](https://github.com/VioletStrelitzia/Strelitzia/releases/latest) 页面随附的 SHA-256 清单。下文保留开发阶段原始包的核对步骤与记录，公开安装包及压缩包已补入许可证。

## main 开发分支的原生检查

在 [`f15a513` 的托管任务](https://github.com/VioletStrelitzia/Strelitzia/actions/runs/52992013891)中，Windows Server 2025 运行了 225 项常规测试，默认跳过 6 项。另行执行两项 [D3D11 离屏测试](research/rendering.md#windows-上少一次往返)。Full、Lite 与模块生命周期也已核对。[前两次失败](engineering/distribution.md#首次接入-windows-时发现的两个边界)促成了恢复稿别名和 WinRT 路径处理的修复。这份记录只适用于该提交。Windows 10/11 真机的显示缩放、输入法、硬件渲染和设备恢复仍需单独检查。

## 0.2.7 新功能

重构建包文件名带 `-r2-`，版本号仍是 0.2.7。K1-A 用于桌面与常规窗口，B3+ 用于紧凑标题栏。原版安装目录、设置、恢复稿和 0.2.7 官方原生模块沿用。

打开独立 PDF 后可连续滚动。页码旁的「连续滚动」切换单页模式并自动保存偏好。按屏阅读用 `PageUp`、`PageDown` 或空格，整页跳转用左右方向键。

首页「打开示例」提供 EPUB、PDF 和 Excel。按 `Ctrl+Shift+J` 切换工作表，选中数据后按 `Ctrl+Enter` 创建 CSV 草稿。Excel 原件保持只读。Parquet 数据、旧 XLS 和 Feather 预览按需调用本机 Python 库，详见[工作表和数组](data-views.md)。

Full 和 Lite 都支持[电子书阅读与批注](reading.md)和[按语言运行代码](modules.md#按语言运行代码)。把离线模块拖入窗口，确认后安装。解释器或编译器需在 `PATH` 中。PDF 文字选择需要 `pdftotext.exe`，也可以直接框选图像。

## 选择发行包

从 [0.2.7 发布页](https://github.com/VioletStrelitzia/Strelitzia/releases/tag/v0.2.7)选择一个版本、一个安装方式。同一版本的 ZIP 和安装程序提供同一份可执行文件。Lite 需要轨迹或 SSH 时，另外复制对应的 `.vmod`，无需重新安装主程序。

| 用途 | 0.2.7 r2 文件 |
| --- | --- |
| Full | [安装版](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.7/Strelitzia-0.2.7-r2-windows-x64-setup.exe) · [便携 ZIP](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.7/Strelitzia-0.2.7-r2-windows-x64.zip) · [校验值](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.7/Strelitzia-0.2.7-r2-windows-x64-SHA256SUMS.txt) |
| Lite | [安装版](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.7/Strelitzia-0.2.7-r2-windows-x64-lite-setup.exe) · [便携 ZIP](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.7/Strelitzia-0.2.7-r2-windows-x64-lite.zip) · [校验值](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.7/Strelitzia-0.2.7-r2-windows-x64-lite-SHA256SUMS.txt) |
| Lite 原生模块 | [轨迹](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.7/Strelitzia-0.2.7-r2-windows-x64-lite-trajectory.vmod) · [SSH / SFTP](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.7/Strelitzia-0.2.7-r2-windows-x64-lite-ssh.vmod) |

完整解压 ZIP 后运行 `Strelitzia\Violet.exe`，随附 12 个示例文件，包括中英文 EPUB、PDF 和 Excel 工作簿。安装版写入 `%LOCALAPPDATA%\Programs\Violet`。Full 和 Lite 的安装版使用同一个目录，切换时先保存并关闭所有窗口。希望两版并存时可将 ZIP 分别解压到不同文件夹。

安装只面向当前用户，不要求管理员权限，不修改默认文件关联。更新前先保存并退出 Strelitzia 或旧版 Violet，再运行新安装包。可从 Windows 的“已安装的应用”中卸载。ZIP 版退出后可自行移除解压目录，请先移出存放在里面的个人文件。

两版共用 `%APPDATA%\Violet\settings.toml` 和 `%LOCALAPPDATA%\Violet\State`。后者包含明文恢复草稿和 `reading-v1` 里的批注。卸载保留这两个位置。编辑含有隐私信息的轨迹时，请使用副本并妥善保管恢复稿。

在下载目录的 PowerShell 里计算所选包的散列值，与清单里对应的一行核对。

```powershell
Get-FileHash .\Strelitzia-0.2.7-r2-windows-x64.zip -Algorithm SHA256
Get-FileHash .\Strelitzia-0.2.7-r2-windows-x64-setup.exe -Algorithm SHA256
```

## 上手

首页「打开示例」中的六份文本示例可直接编辑，首次保存会询问位置。0.2.6 增加的 EPUB、PDF 和 Excel 示例按只读方式打开。批注保存在本机，表格可转成 CSV 草稿。直接打开 ZIP 中 `Examples` 下的文本文件时，保存会修改解压后的对应文件。

按 `F10` 打开主菜单，`Shift+F10` 打开文档菜单。`Ctrl+P` 可切换文件、命令、最近工作区和示例。多份文件需要保存时使用 `Ctrl+Alt+S`。退出确认框中，`Tab` 或方向键选择操作，`Enter` 确认，`Esc` 返回窗口。

按 `Ctrl+Shift+M` 管理[离线模块](modules.md)，`Ctrl+Shift+H` 预览[跨文件替换](workspace.md)，`Ctrl+O` 打开文件，按 `Ctrl+Shift+O` 打开文件夹。也可以拖入文件或文件夹。`Ctrl+E` 切换源码，`Ctrl+Shift+E` 切换阅读模式，`Alt+Z` 切换软换行。更完整的快捷键见[项目说明](../MANUAL.zh-CN.md#阅读和编辑)。

- 用 `Examples\typography.md` 查看中文段落中的行内公式、矩阵和上下标。中文字体、数学排版和 Mermaid 图表都内置在程序里。
- 用 `Examples\conversation.jsonl` 试读合成对话。可用 `Ctrl+Shift+T` 选择轨迹结构。内置 Zstandard 支持 `.jsonl.zst` 等压缩轨迹，编辑后请另存为未压缩文本。
- Git 面板需要可在命令行调用的 Git。远程目录使用支持 `SSH_ASKPASS_REQUIRE` 的 OpenSSH 客户端，在「远程」面板连接。详见 [SSH 使用说明](ssh.md)。
- 本地 PDF 预览调用 Windows 系统组件。Wine 缺少该组件，已验证不可用时的提示，实际渲染仍待 Windows 真机确认。如需文字搜索、拖选和目录跳转，需安装提供 `pdftotext.exe`、`pdfinfo.exe` 和 `mutool.exe` 的本地工具。独立的 `.tex` 文档需先在外部编译，再按 `Ctrl+Alt+B` 打开旁边的同名 PDF。Windows 版暂不支持内置 TeX 编译和 SyncTeX。

打开单个本地文件时，读取与窗口初始化同时进行。普通文本含有零字节时会限制编辑。损坏或加密的工作簿和电子书可能无法预览。

本地文件写入期间可以继续编辑和保存。多次按 `Ctrl+S` 时，Strelitzia 会在前一次保存成功后写入最后一次按键时的内容。后续输入仍需手动保存。外部修改会触发重新核对，未保存的内容留在窗口里。

## 0.2.7 r2 发布检查

在独立 Wine 环境中核对了 Full 和 Lite 的版本、ZIP 清单、安装和卸载。安装后的程序与 ZIP 内的程序字节一致。先用首发 Lite 安装 SSH 和轨迹模块，再启动 r2，两个模块都显示为已安装。Windows 真机 PDF 渲染、输入法与图形驱动没有在本次重打包中验证。

## 0.2.7 首发检查

在隔离的 Wine 环境中分别核对 Full 和 Lite 的校验值、便携包、版本号、安装与卸载。安装后的主程序与相应 ZIP 里的程序逐字节一致。Lite 另行安装了本版 SSH 和轨迹模块，并核对启用状态。安装程序未签名。Wine 无法验证 Windows 原生 PDF 渲染，连续阅读截图来自 Linux。

## 0.2.6 发布检查

| Windows x64 | 主程序 | ZIP | 当前用户安装程序 |
| --- | ---: | ---: | ---: |
| Full | 37.59 MiB | 18.50 MiB | 13.62 MiB |
| Lite | 36.98 MiB | 18.31 MiB | 13.49 MiB |

在临时 Wine 环境中验证了 Full 和 Lite 的安装程序、便携 ZIP 和模块命令。安装后的程序与对应 ZIP 内的 `Violet.exe` 逐字节相同。实际打开并操作了 XLSX、MOBI、EPUB 和 NPZ。Windows 系统 PDF 组件、中文输入法与真实显卡仍待真机验证。[验证记录](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.6/Strelitzia-0.2.6-verification.json)

## 0.2.5 发布检查

| Windows x64 | 主程序 | ZIP | 当前用户安装程序 |
|---|---:|---:|---:|
| Full | 36.93 MiB | 18.12 MiB | 13.36 MiB |
| Lite | 36.28 MiB | 17.91 MiB | 13.21 MiB |

在 Wine 10.0 下核对了两个安装包与便携包的主程序、许可和说明，使用 Windows Python 3.12.10 运行了带中文和空格路径的示例，并验证中文输出和 EPUB 批注保存。另检查了 Lite 两项原生模块的安装。本次没有覆盖 Windows 真机或原生 PDF 渲染。详见[验证记录](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-verification.json)。

## 0.2.4 本地发行

| Windows x64 | 主程序 | ZIP | 当前用户安装程序 | 程序 SHA-256 前十位 |
|---|---:|---:|---:|---|
| Full | 36.33 MiB | 17.82 MiB | 13.17 MiB | `8848d9eb28` |
| Lite | 35.78 MiB | 17.65 MiB | 13.06 MiB | `2227fd9a6e` |

Full 和 Lite 均在临时 Wine 环境中安装并打开了首页与「关于」。安装程序创建了开始菜单快捷方式，安装后的 `Violet.exe` 与同版 ZIP 内的程序逐字节相同。两版的主程序和安装器均包含与 F+ 原稿配套的九档 ICO 图像。功能图标字体随程序内嵌，用户无需另行安装。

在相同的 Wine 环境中打开 Full 0.2.3 和 0.2.4，标题栏与首页的 Strelitzia 文字区域逐像素一致。见[两版字标](brand/windows-wordmark-comparison.png)和[新版首页](brand/windows-f-plus-home.png)。跨平台使用不同的本机衬线字体时，字形仍可能不同。

Wine 在两个版本上都记录了 DirectComposition、精密触控板不可用以及系统未实现和找不到文件的提示，窗口使用备用交换链显示。安装包尚未签名。本轮未在 Windows 真机检查，也未运行性能基准或回归套件。

## 0.2.3 本地发行

| Windows x64 | 主程序 | ZIP | 当前用户安装程序 | 程序 SHA-256 前十位 |
|---|---:|---:|---:|---|
| Full | 38.26 MiB | 18.65 MiB | 13.75 MiB | `414ed37b6a` |
| Lite | 37.74 MiB | 18.49 MiB | 13.66 MiB | `a955ac547d` |

Full 和 Lite 都在独立 Wine 环境中安装并实际打开。安装后的程序分别与对应 ZIP 内的 `Violet.exe` 逐字节核对。用 `Ctrl+Shift+F` 查 `field-note` 时，两版均找到 `field-note.csv` 的文件名和 `readme.md` 的一处正文匹配。按回车后进入表格，文件内容保持不变。[查看窗口截图](brand/windows-filenames.png)

安装包尚未签名。此次没有在 Windows 10 或 11 真机验收，也未运行性能基准或完整回归。

## 0.2.2 本地发行

| Windows x64 | 主程序 | ZIP | 当前用户安装程序 | 程序 SHA-256 前十位 |
|---|---:|---:|---:|---|
| Full | 38.26 MiB | 18.65 MiB | 13.76 MiB | `972f62488f` |
| Lite | 37.69 MiB | 18.47 MiB | 13.63 MiB | `5af5bf40fe` |

在 Linux 的独立 Wine 目录中，依次运行 Full 和 Lite 安装包，两版都创建了开始菜单快捷方式。安装后的 `Violet.exe` 与对应 ZIP 中的程序逐字节相同。打开[Full 首页](brand/windows-home.png)和[Lite 快速打开](brand/windows-picker.png)，使用键盘关闭窗口，两版均正常退出。

上述窗口来自 Wine。当前版本未签名，未在 Windows 10 或 11 真机检查输入法、显示缩放、Direct3D 驱动或 PDF，也没有运行性能基准和回归套件。

## 0.2.1 验证范围

| Windows x64 | 主程序 | ZIP | 当前用户安装程序 | 程序 SHA-256 前十位 |
|---|---:|---:|---:|---|
| Full | 38.01 MiB | 18.56 MiB | 13.70 MiB | `d653ace884` |
| Lite | 37.49 MiB | 18.39 MiB | 13.59 MiB | `f205709e2d` |

本版采用飞鹤应用图标，开始菜单、安装与卸载界面显示 Strelitzia，沿用 `Violet.Workstation` 注册标识。升级时保留旧版的目录、主程序路径和个人设置，原版本的模块文件也保留。Lite 需要与当前主程序匹配的模块。

在 Linux 上交叉构建并检查 ZIP、安装包和离线模块。Wine 中的检查使用独立用户目录，从 0.2.0 升级，检查快捷方式、安装文件与 ZIP 内程序的一致性、合成设置和恢复稿。认证使用本地演示程序，检查命名管道和模拟 SFTP 主目录及文件树。Linux 使用真实 OpenSSH 客户端连接本机隔离的测试服务。Windows 10/11 真机上的系统 OpenSSH、输入法和显卡行为尚未验证。本版未签名，亦未重新测量下方的历史性能数据。

## 0.2.0 包验证

| Windows x64 | 裸程序 | ZIP | 安装包 | 解压后全部文件 | 含两种能力的总量 |
| --- | ---: | ---: | ---: | ---: | ---: |
| Full | 36.83 MiB | 17.99 MiB | 13.67 MiB | 37.64 MiB | 37.64 MiB |
| Lite | 36.30 MiB | 17.81 MiB | 13.56 MiB | 37.11 MiB | 38.46 MiB |

解压后包含示例、说明和许可文件。最后一列按下载解压目录加已安装的模块文件计算，未计配置、系统组件和 NSIS 卸载器。Lite 的轨迹包 0.37 MiB，SSH 包 0.99 MiB。两个模块启用 ThinLTO 后，合计从 8.68 MiB 降到 1.35 MiB。日常会用这些功能时建议选择 Full，可少存一份动态库及其独立运行时。

在隔离的 Wine 10 中运行本轮交叉编译出的 155 项常规测试和两项专项测试，全部通过。Full 和 Lite 各通过 ZIP / 安装目录内容比对、0.1.2 升级、重装、卸载、保留用户文件与恢复稿夹具、八个示例、非法字节保护和 10 万事件的末条编辑、手动保存与撤销。Lite 还验证了两种离线包独立安装、启停、卸载、错误种类拒绝和切换版本后保留模块。两版程序逐一检查过 16 个 D3D11 着色器和两份中文字体。详见[构建材料与验证数据](measurements/2026-12-29-windows-x64-0.2.0.json)。

探针第一版在 Wine 中出现关闭检查失败。收窄到测试子进程名为 Violet 的可见窗口并增加退出诊断后，两版各 6 次采样均完整结束。此项只验证采样程序能工作。Windows 10 / 11 真机、MSVC、实际输入法、Direct3D 驱动和 PDF 显示仍待验收，测试包没有 Authenticode 签名。

新增文件通知合并后，Full 与 Lite 各测试一次主动打开的 `.tmp-记录.txt`。文件由外部进程写入带 BOM、CRLF 和 Emoji 的新内容，不按 F5。正文末尾输入、保存和撤销保存后均核对全部字节，避免把旧缓冲区误写回磁盘。

### 在新的源码目录复现 0.2.0

在 Linux 上重新解包已归档的 MinGW-w64 交叉工具链，核对 1,335 份 Cargo 仓库缓存记录、16 个着色器和依赖锁。在[监听修复前的 Windows 验证版](measurements/2026-12-29-windows-reference-0.2.0.json)中，用相同的源码和工具进行了三次对照。每次都从空的 Cargo 构建目录开始。

| 构建方式 | 与已测试的程序及模块逐字节相同 |
| --- | ---: |
| 随机输出目录，未固定补丁依赖位置 | 0/4 |
| 仅恢复发布时的构建目录 | 4/4 |
| 在另一份全新源码中重建并按记录还原相对路径 | 4/4 |

更新 Linux 输入法依赖并合并监听修复后，沿用已验证的两平台构建清单。再次解压交叉工具链与源包，从空目录重建 Windows 的 13 个补丁依赖和两个版本，程序与模块仍有 4/4 个逐字节相同。

首轮程序大小相同，代码段等内容和摘要不同。普通构建会按临时目录生成依赖标识。即使已经移除用户目录的绝对路径，当时的 Full 和 Lite 中分别仍有 103、105 处包含这一标识的相对路径。这里核对的是产物的完整 SHA-256，未对文件做字节替换或忽略差异。

[复现脚本](../tools/reproduce.py)在新的私有目录里检查待构建源码，再从锁定的依赖源包生成补丁副本，核对每个目录的内容后按[发行记录](../tools/release-layout.json)安排相对路径。可以从当前版本的干净源码副本执行。需先准备与原记录匹配的交叉编译器、Rust 目标库、着色器、离线 Cargo 缓存和发行清单，见[环境恢复](storage.md#本机的-windows-交叉编译工具)。

~~~sh
sh RESTORED/env.sh python3 -B tools/reproduce.py windows --reference dist
~~~

第三轮复核覆盖两个 ZIP 内的 `Violet.exe` 及两个原始 `.vmod`，未要求 ZIP 元数据或 NSIS 安装程序本身可逐字节复现。原安装程序和压缩包另有 SHA-256 核验和 Wine 安装验证。最后加入的字形准备仅在 Linux 调优配置下启用，Windows 程序与先前通过 Wine 的版本字节完全相同。详见[重建与对照记录](measurements/2026-12-29-windows-x64-0.2.0.json)。

### 0.2.0 工作区替换与关闭检查

对已打包的 Full 和未装模块的 Lite，用中文目录名和两份含有 Emoji 的合成文档运行 `Ctrl+Shift+H`，在三处命中里取消一处。应用时核对原件不变，分别保存、撤销并检查两份文件的完整字节，覆盖 UTF-8 BOM、CRLF 和 LF。两个版本均完成整套验证。

[较早的候选版](measurements/2026-12-29-windows-reference-0.2.0.json)第一次补测 Lite 时，在两份文档已经还原后，未通过“正常退出且日志没有 panic”的合并断言，当时的脚本没有记录退出码和日志尾部。补上诊断后，用相同程序重跑整套测试并另做两版各 10 次连续启动、替换、撤销和退出检查，均通过。初次失败原因尚未确认。当前两版分别重做了整套检查和 10 次独立的替换与退出检查，均通过。可以设置 `VIOLET_REVIEW_ROUNDS=10` 并运行 `sh tools/smoke windows-review dist` 复测，Lite 另设 `VIOLET_EDITION=lite`。每组启动前都会校验 ZIP 和清单，在私有 Wine 前缀中操作。

### 0.2.0 轨迹兼容性复测

在新的 Wine 前缀中，轮换 0.1.2、0.2.0 Full 和装有轨迹模块的 Lite，对四个合成文件各执行一轮预热和六轮测量。84 次都等到完整事件数和最后一条事件进入视口，核对阅读后原件摘要。109.05 MiB 文件包含 100,000 个事件。另在两份独立副本上修改最后一条，手动保存并逐字节核对，再撤销保存并核对全文，均通过。

| 合成历史的中位数 | 0.1.2 | 0.2.0 Full | 0.2.0 Lite |
| --- | ---: | ---: | ---: |
| 启动至完整首屏 | 776.14 ms | 762.30 ms | 806.06 ms |
| Ctrl+End 至最后一项 | 18.18 ms | 19.84 ms | 19.52 ms |

这些数值含 Wine 启动和软件绘制的开销，仅用于同环境检查。程序开始读取和索引的时机也有变化，不能把日志中的文件任务耗时当作单独的磁盘读取时间。原始记录中缺少只读预览的计时点时，不能据此推断预览已显示或计算节省的时间。

### 退出状态的独立核对

在完成上面的 84 次检查前，三批测试都在进入末条事件后中断。各自已完成的 64、23、65 行记录和其他诊断结果见[退出检查原始数据](measurements/2026-12-30-wine-exit-0.2.0.json)。第一批是 0.1.2 和 `messages.json`，当时只有合并的退出检查失败，无法追溯退出码。第二批是 Full 和 `large-history.jsonl`，第三批是 Lite 和 `messages.json`。后两次宿主进程均返回 `-9`，未捕获 Rust panic，文件摘要不变。三批的已完成计时没有拼进完整批次。

只等待子进程可能漏掉最后的诊断输出。反过来，单纯等到管道的所有写端关闭，又可能被其他继承写端的进程拖住。最终的[进程监测](../tools/windows/process_log.py)在等待退出时读取输出，确认目标进程结束后取完已经就绪的输出。非零退出和超时依旧按失败处理。用 `python3 -B tools/test-wine-output.py` 可单独测试保留写端、错误退出、大量输出和超时。

额外检查均在新建的 Wine 前缀中进行。通过一个查询用的进程句柄等待指定测试程序，读取 Wine 内部报告的 Windows 退出码。另记录该私有 Wine 服务器对被测进程的结束信号。先用 6 次小样本核对观察程序，再做以下独立对照。

| 对照 | 测试程序 | Windows 退出码为 0 | Linux 宿主退出码为 0 | 观察到服务器向被测进程发送 `SIGKILL` |
| --- | --- | ---: | ---: | ---: |
| 两类曾中断的文件 | 每版 36 次 | 108/108 | 108/108 | 0 |
| 四类文件，移除 Windows 观察进程 | 每版 40 次 | 未采集 | 119/120 | 1 |
| 四类文件，观察进程与显示等待重叠 | 每版 48 次 | 144/144 | 142/144 | 2 |

最后一组中，Full 的两次 Linux 宿主异常分别发生在关闭后的约 552 与 544 ms，Windows 退出码均为 0。在第 120、240、400 ms，宿主的主线程与软件绘制线程仍处于等待状态。记录可以确认信号来自该测试的 Wine 服务器。Wine 10.0 在[处理最后一个 Windows 线程](https://github.com/wine-mirror/wine/blob/wine-10.0/server/process.c#L888-L945)时保存退出码，启动[宿主进程清理计时器](https://github.com/wine-mirror/wine/blob/wine-10.0/server/process.c#L563-L589)。这两个状态可能不同。现有证据无法确定等待的具体锁或将这个解释逐一套用到前三次中断。报告保留异常宿主退出，Windows 真机仍需另测。

### 大文件保存与恢复

在 Wine 10 中追加的 109 MiB 合成轨迹测试，曾在轮询保存进度时遇到目标路径短暂不存在。对单独的两文件夹具监测目录事件，可以观察到旧名先被移走，再由暂存件接替。该观察仅对应本次兼容层环境。微软的 [ReplaceFileW 错误与备份语义](https://learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-replacefilew)还说明，未指定备份路径时，有些失败可能使目标名消失。

Strelitzia 写入同目录临时文件，先同步并核对原件摘要。Windows 在调用系统替换接口时显式传入同卷备份路径，保留系统的 ACL 和属性合并检查。成功时核对文件身份并清理旧件。失败时，若原件已被移动，程序以禁止覆盖的方式尝试移回。若目标位置已有新文件，两个版本都会留下，错误提示给出 `.violet-save-*/原文件名` 的位置。进程异常退出后如果发现这类目录，请先对照内容。Windows 专项用例模拟了旧件已移走时的失败、恢复前目标名已被另一份文件占用，以及成功替换后清理备份。最终两版的保存轮询未再采到目标名缺失或不完整内容。轮询无法排除极短的路径空档，仍应避免多个程序同时覆盖同一文件。

下图是 0.1.2 的历史记录，展示 Windows 版在 Wine 中打开[合成轨迹](traces/trajectory.json)的实际窗口。另见[中文与公式排版](windows-0.1.2-formulas.png)。

![Violet 0.1.2 轨迹阅读](windows-0.1.2-trajectory.png)

### Windows 包验证

以下为 0.1 系列历史记录。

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
python -B tools/windows/build.py --target x86_64-pc-windows-msvc --edition full --tests --package
python -B tools/windows/build.py --target x86_64-pc-windows-msvc --edition lite --package
```

0.3 开发构建在原生 SDK 编译着色器时启用 [Gray8 图像和 D3D11 采样](../tools/windows/gray-d3d.patch)。`GPUI_SHADERS_DIR` 指向外部预编译文件时，构建器保留原有 BGRA 格式，避免把亮度通道误画成红色。原生验证入口见[测试说明](engineering/testing.md#页面单通道显示)。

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
python3 -B tools/windows/build.py --target x86_64-pc-windows-gnu --edition full --tests --package
python3 -B tools/windows/build.py --target x86_64-pc-windows-gnu --edition lite --package
sh tools/smoke windows
VIOLET_EDITION=lite sh tools/smoke windows
```

最后两条命令使用 Wine、Xvfb、D-Bus 和 xdotool，在独立用户目录内校验包、安装与重装、输入、保存、撤销、渲染图表和卸载。还会生成 10 万条消息的合成轨迹，跳到末条，在阅读视图中编辑，并核对保存与撤销结果。可用 `sh tools/smoke windows /path/to/dist` 指定其他发行目录。兼容层下的测试耗时不能作为 Windows 真机启动与内存指标。另可运行 `VIOLET_WINE_ROUNDS=6 sh tools/smoke windows-measure dist` 复测四档轨迹，需要在 `dist` 保留 0.1.2 的 ZIP 与校验清单。

## 公开发布前

Windows 构建脚本支持 `--certificate` 指定本机证书存储区中的证书指纹，`--timestamp-url` 可指定 HTTPS 时间戳服务。在 Windows 上安装 SignTool 后，脚本可签名程序和安装包并验证签名。当前本地测试包未签名。

在 Windows 10 和 11 上还需分别检查首次启动、进程工作集、Direct3D 11、中文输入法候选与撤销、跨显示器缩放、PDF 渲染和离线模块安装。真机报告应标明系统版本、GPU 与驱动、显示缩放、输入法版本、可执行文件摘要和测试次数。Wine 结果单列。

## 在兼容层运行交叉编译测试

交叉构建加 `--tests` 会依据 Cargo 的机器可读输出，在 Windows 目标的 release 目录写入 `violet-tests.json`，记录本轮测试二进制和摘要。设置 `VIOLET_WINE_GIT_ZIP` 为 MinGit 的本地 ZIP 路径，`VIOLET_WINE_GIT_SHA256` 使用对应的已核对摘要。在 Linux 上的项目根目录运行 `sh tools/smoke windows-tests /path/to/x86_64-pc-windows-gnu/release`。每次使用临时 Wine 前缀。`VIOLET_UPGRADE=1` 还可在包验收时验证从保留的 0.1.2 安装程序升级，并检查现有笔记、偏好与恢复稿夹具。

## Windows 原生启动采样

[独立测量程序](../tools/windows/probe.rs)使用系统 API 观察它自己启动的 Violet 子进程，按进程 ID 定位窗口。它在新临时目录里建立空目录、双语 Markdown 和 10 MiB 文本，隔离用户配置和恢复目录，关闭子进程后移除临时夹具。探针不操作用户已有窗口。

在装有 Rust 的 Windows x64 开发终端中，先解压发行包，再执行下列命令。发行目录也提供单独的 `Violet-0.2.0-windows-x64-probe.exe`，使用它时可以跳过编译并替换后续命令中的探针文件名。采样期间会短暂显示测试窗口。

~~~powershell
rustc --edition 2024 -O tools/windows/probe.rs -o violet-probe.exe
Get-FileHash .\Violet\Violet.exe -Algorithm SHA256
.\violet-probe.exe .\Violet\Violet.exe 50 | Out-File -Encoding utf8 startup.csv
.\violet-probe.exe .\Violet\Violet.exe 3 --stages | Out-File -Encoding utf8 resident.csv
~~~

`round=0` 是预热。`window_us`、`paint_us`、`ready_us` 测量从创建进程到父进程收到对应日志的时间，空目录的 ready 使用文件树绘制标记。`window_visible_us` 是首次观察到可见窗口的时间，不能代替可辨认文字的像素检测。`--stages` 额外记录就绪后 5 秒、30 秒的工作集与私有提交量。Windows 工作集与 Linux 的 PSS 口径不同。脚本会将兼容层标为 `wine`，与真机 `windows` 区分。

### 汇总启动探针

本轮另用实际发行探针和两个 ZIP 中的程序校验了导入流程。在临时 Wine 环境里，Lite 运行 2 个正式轮次，连预热共 9 行。Full 运行 1 个分阶段正式轮次，连预热共 12 行。两次探针运行都正常退出，启动前后的程序和探针摘要一致。命令行导入与直接解析同一批输出所得数值一致。[原始记录](measurements/2026-12-29-windows-x64-0.2.0.json)中的 `probe_reporting` 保存了全部行和统计量。另有 6 项合成测试，覆盖预热排除、分阶段计数、失败退出、混合环境和拒绝覆盖。这个检查验证采样程序和导入流程，无法替代真机测试。

如果有 Python 3.11 或更新版本，可在源码根目录运行[采样和统计脚本](../tools/windows/startup.py)。两版都使用同一个探针。下面假设已将某一个 ZIP 的 `Violet` 目录解压到当前目录。直接启动前后会核对 `Violet.exe` 和探针与本次[验证清单](measurements/2026-12-29-windows-x64-0.2.0.json)中的摘要，使用本地可信来源的源码和程序。

~~~powershell
python -B tools/windows/startup.py --run .\Violet\Violet.exe --probe .\dist\Violet-0.2.0-windows-x64-probe.exe --rounds 50 --out startup.json
python -B tools/windows/startup.py --run .\Violet\Violet.exe --probe .\dist\Violet-0.2.0-windows-x64-probe.exe --rounds 2 --stages --out memory.json
~~~

每轮依次启动空目录、双语 Markdown 和 10 MiB 文本三个窗口，另有一轮预热。开启 `--stages` 会为每个正式窗口等待约 30 秒，以上第二条约需三分钟。只想导入已经存在的 CSV 时可在任意平台执行下面的命令。导入不会运行任何程序，报告中的 `launched` 为空。独立 CSV 无法证明所用程序或关闭状态。

~~~powershell
python -B tools/windows/startup.py --csv startup.csv --rounds 50 --out imported.json
python -B tools/test-windows-startup.py
~~~

- 保留全部原始数值和 CSV 摘要，统计时排除第 0 轮预热。每次启动只计算一次首绘和就绪，分阶段保留内存、采样时刻和 DPI。P95 和 P99 使用向上取整的最近秩。`working_set_mib`、`private_mib` 和 `peak_working_set_mib` 采用 Windows 进程计数器。缺失或为零的私有内存与峰值计数器不参与分组汇总，原始数值保留。
- `--rounds` 填写正式轮数。导入多阶段 CSV 时也要指定 `--stages`。遇到缺轮、顺序错误、混入 Wine 与原生 Windows、日志标记不一致或输出文件已存在，脚本会拒绝生成报告。直接启动模式还要求探针正常退出。另行记录 GPU、驱动、显示器、系统缩放及输入法配置。
- 这套工具记录普通启动，未控制系统文件缓存。空窗的绘制时间、窗口可见标志和编辑器真正就绪分开统计。`paint_at_most_60ms` 和 `editable_at_most_70ms` 是各自满足条件的样本数。请连同对应任务的轮数一起查看。
