# Full、Lite 与离线模块

[运行代码](#按语言运行代码) · [安装轨迹或 SSH](#安装和切换轨迹与-ssh) · [排查问题](#常见问题) · [下载 0.2.5](https://github.com/VioletStrelitzia/Strelitzia#下载)

| 需要什么 | Full | Lite |
| --- | --- | --- |
| 写作、代码编辑、本地工作区、表格、电子书和 PDF | 内置 | 内置 |
| 运行单个源文件 | 自带十种语言的运行配置，按需启用 | 同 Full |
| Agent 轨迹、SSH / SFTP | 内置 | 选择同平台、同一次构建的原生模块 |

**语言模块负责启动工具。** 即使 Python 模块已安装，仍需在本机安装 Python。SSH 和轨迹是另外两种模块，仅 Lite 需要安装。按 `Ctrl+Shift+M` 打开模块面板。

## 按语言运行代码

以 [`angles.py`](example/Spiral/angles.py) 为例。先安装 Python 3 并将其加入 `PATH`，然后启动 Strelitzia。打开保存到本地的脚本，按 `Ctrl+F5`，核对文件名和工具后确认。第一次可以同时启用 Python 模块。运行成功后，底部显示 `137.508°` 和五组坐标。

![0.2.6 的模块面板和 Python 输出](brand/0.2.6-ui-run.png)

| 操作 | 0.2.5 下载版 | 0.2.6 源码预览 |
| --- | --- | --- |
| 查看运行环境 | 模块页列出所需工具 | 当前语言排在最前，显示检测到的命令，悬停查看路径。只检查命令是否存在，版本需自行确认。 |
| 发送一行输入 | 点击输出栏的「输入」，回车发送 | 点击底部输入行或按 `Ctrl+Alt+Enter`。回车后可以继续输入。「EOF」结束标准输入。 |
| 再次运行 | `Ctrl+F5` 重新确认 | 文件和保存状态不变时可点击「重新运行」。修改后需重新确认。 |
| 定位报错 | 根据文件名和行号定位 | 点击带箭头的诊断行，跳回运行时同一版本的源码。 |
| 安装语言包 | 在面板逐项安装，合集需先解压 | 可直接拖入单包或 `runners.zip`，先校验后安装。「补齐语言模块」会保留已停用的模块。 |

两版都支持 `Ctrl+J` 收起或展开输出，`Shift+F5` 停止程序。输出面板按行发送输入，单行上限 8 KiB。需要完整交互式终端的程序请在终端中运行。

### 语言与工具对照

[下载 0.2.5 全部语言模块](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-runners.zip) · [逐个下载](https://github.com/VioletStrelitzia/Strelitzia#下载) · [查看运行配置](../crates/violet-modules/runners/)

| 模块标识 | 文件 | 本机工具 |
| --- | --- | --- |
| `python` | .py、.pyw、.python | Python 3.7 或更新版本，Linux 优先 python3，Windows 优先 python。使用 UTF-8 模式 |
| `javascript` | .js、.cjs、.mjs | Node.js |
| `typescript` | .ts、.cts、.mts | 建议 Node.js 24，使用原生类型擦除，不做类型检查或 JSX 转译 |
| `c` | .c | GCC、Clang 或 cc，C17 |
| `cpp` | .cpp、.cc、.cxx、.c++、.C | G++、Clang++ 或 c++，C++20 |
| `rust` | .rs、.rust | rustc，2024 edition |
| `go` | .go | go build |
| `java` | .java | 支持源码启动的 JDK 11 或更新版本 |
| `bash` | .bash、.sh | Bash |
| `ruby` | .rb | Ruby |

### 执行范围与文件保护

- **只运行可信代码。** 程序具有当前用户的权限，工具自身可能读取环境变量、写入缓存或访问网络。Strelitzia 从 `PATH` 的绝对目录查找工具，Windows 使用 `.exe`，不会自动执行项目中的启动配置。
- 单文件上限为 8 MiB。远程、只读、分块浏览、冲突或正在保存的文件不能运行。已保存的文件在原目录执行，运行前复核磁盘内容。
- 有未保存的修改时，运行临时副本，工作目录仍为原目录。依赖脚本位置的相对导入可能有所不同。首页 Python 示例使用独立的临时目录。
- 每个窗口一次运行一个程序。编译和运行共享 120 秒与 256 KiB 的输出限制，最多显示 4,096 行。编译失败不会启动目标程序，退出后清理临时副本和编译产物。

## 安装和切换轨迹与 SSH

1. **确认平台和版本。** 在命令面板搜索「关于」查看版本。使用 0.2.5 Lite 时，从[下载表](https://github.com/VioletStrelitzia/Strelitzia#下载)选择对应平台的轨迹或 SSH 模块。自己构建 Lite 时，请使用同一次构建输出的模块。
2. **选择文件。** 在模块面板点击对应行的文件夹，或用 `Ctrl+Alt+1` 输入轨迹包路径、`Ctrl+Alt+2` 输入 SSH 包路径。0.2.6 也支持将文件拖入窗口并核对后安装。
3. **开始使用。** 安装轨迹模块后，打开的 JSON 和 JSONL 会重新识别，正文、选区和撤销历史保持不变。使用 SSH 时按 `Ctrl+Alt+O` 主动连接。
4. **停用或卸载。** 电源图标切换启用状态，垃圾桶卸载模块。已加载的原生模块会保留到进程退出，以保护当前文档和传输。保存工作，关闭各个窗口后再启动即可完成。

### 命令行示例

以下命令在解压后的 Linux 0.2.5 Lite 目录执行，假设两个配套模块位于 `/media/usb`。Windows 请改用 `.\Violet.exe` 和 Windows 模块的实际路径。

```sh
./violet --modules
./violet --install-module python
./violet --install-module trajectory /media/usb/Strelitzia-0.2.5-linux-x64-lite-trajectory.vmod
./violet --install-module ssh /media/usb/Strelitzia-0.2.5-linux-x64-lite-ssh.vmod
./violet --modules
```

`--disable-module`、`--enable-module` 和 `--uninstall-module` 后接模块标识，例如 `./violet --disable-module python`。安装外部语言包时，在模块标识后加文件路径。

## 常见问题

| 现象 | 处理方法 |
| --- | --- |
| 打开 `.vmod` 只看到一行 JSON | 在 0.2.5 中按 `Ctrl+Shift+M`，用对应语言旁的文件夹按钮选包。也可直接安装随程序提供的配置。 |
| 模块已启用，运行时提示缺少工具 | 在终端检查对应命令。更新 `PATH` 后重启 Strelitzia。0.2.6 可在模块页刷新检测结果。 |
| SSH 或轨迹包提示不匹配 | 核对系统、版本和构建来源。升级后用新主程序配套的模块。旧包仍可供旧版本使用。 |
| 命令行检查显示 `Invalid` | 已安装的模块与预期内容不符。请用同次构建的可信文件重新安装。 |
| 想预览 Parquet 数据或旧 XLS | 需要本机 Python 和[对应的数据读取库](data-views.md#按需预览数据)。启用 Python 运行模块不会安装这些库。 |

## 本地状态和版本

- Linux 默认目录为 `~/.local/state/violet/modules/`，设置 `XDG_STATE_HOME` 后使用其下的 `violet/modules/`。Windows 使用 `%LOCALAPPDATA%\Violet\State\modules`。
- SSH 和轨迹按版本与摘要分别存放。构建 Lite 时将配套原生模块的 BLAKE3 摘要写入主程序，安装及首次加载时核对。语言配置按内容保存在 `modules/runners`，相同配方可以复用。
- 工作区中的同名文件不会自动加载。程序不带在线模块下载器。核对安装文件请使用对应 Release 的 [SHA-256 清单](../DISTRIBUTION.md#download-verification)。

## 0.2.6 预览构建大小

以下为[源码预览](../SOURCE.md)的本地构建结果。两个版本都包含 EPUB、Excel 和 PDF 示例。Linux 的便携包是 tar.xz，Windows 的便携包是 ZIP。表中使用 MiB，单文件大小取自实际构建，未计可选外部工具。

| 平台 | Full 主程序 | Lite 主程序 | Full 便携包 | Lite 便携包 |
| --- | ---: | ---: | ---: | ---: |
| Linux x64 | 48.71 | 47.89 | 16.80 | 16.63 |
| Windows x64 | 37.59 | 36.98 | 18.50 | 18.31 |

升级到这套 Lite 时，请选用配套的 0.2.6 SSH 和轨迹包。0.2.5 的已安装模块和恢复稿会保留。语言模块按内容核对，相同配方可以继续使用。

## 0.2.5 下载与大小

Full 已内置轨迹和 SSH。Lite 可通过 `Ctrl+Shift+M` 分别安装。Windows 和 Linux 使用各自的原生模块。语言模块在两个系统上通用。

| 平台 | 轨迹 | SSH / SFTP |
|---|---|---|
| Windows x64 | [0.37 MiB](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-windows-x64-lite-trajectory.vmod) | [1.02 MiB](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-windows-x64-lite-ssh.vmod) |
| Linux x64 | [0.44 MiB](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-linux-x64-lite-trajectory.vmod) | [1.27 MiB](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-linux-x64-lite-ssh.vmod) |

| 系统 | Full 主程序 | Lite 主程序 | Full 压缩包 | Lite 压缩包 |
|---|---:|---:|---:|---:|
| Windows x64 | 36.93 MiB | 36.28 MiB | [18.12 MiB](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-windows-x64.zip) | [17.91 MiB](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-windows-x64-lite.zip) |
| Linux x64 | 48.17 MiB | 47.39 MiB | [16.61 MiB](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-linux-x64.tar.xz) | [16.45 MiB](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-linux-x64-lite.tar.xz) |

## 0.2.4 历史分发大小

以下为 0.2.4 实际文件大小，单位为 MiB。压缩包包含程序、说明、许可和示例。Lite 的两项可选模块单独提供。需要经常使用两项功能时，Full 占用的总安装空间更小。

| 平台与版本 | 主程序 | 压缩包 | 轨迹模块 | SSH 模块 |
|---|---:|---:|---:|---:|
| Linux Full | 47.59 | 16.41 | 内置 | 内置 |
| Linux Lite | 46.81 | 16.24 | 0.44 | 1.27 |
| Windows Full | 36.33 | 17.82 | 内置 | 内置 |
| Windows Lite | 35.78 | 17.65 | 0.37 | 1.02 |

## 接口和构建

接口入口为 `violet_module_v1`。ABI 版本、类型和表长度见 [violet-modules](../crates/violet-modules/src/lib.rs)。跨库只传固定布局的记录、借用字节、数字、回调和不透明句柄，分配对象由原模块释放。轨迹投影通过[映射接口](../crates/violet-records/src/abi.rs)读取主程序已定位的 JSON 条目，回传正文、名称、时间等源范围。SSH 模块使用系统 OpenSSH，SFTP 会话和请求留在模块中。跨库只传连接参数与临时通道标识，凭据从当前窗口直接交给 OpenSSH 助手。主程序复用相同远程身份的会话，并在同一时刻只允许一个工作线程使用其句柄。

在 Linux 源码根目录准备锁定依赖后运行以下命令。发布脚本另支持按启动轨迹训练的 `profiled` 模式，详见[性能记录](performance.md)。

~~~sh
VIOLET_EDITION=full sh tools/verify packed
VIOLET_EDITION=lite sh tools/verify packed
python3 -B tools/package-linux.py
~~~

两套可信的 Linux Lite 构建可用以下命令检查升级。两个路径均指含 `violet-lite` 和 `modules/*.vmod` 的构建输出目录。测试在同一临时状态目录中安装、切换、卸载，检查先前文件和模拟草稿。两版共享相同摘要的包时，会核实它们能否按版本复用。

~~~sh
python3 -B tools/test-module-upgrade.py OLD_DIST NEW_DIST
~~~

0.2.0 的历史验证从 Linux Lite `9b7626ab` 更新至 `fa7c8806`，两种模块的内容和摘要都相同，直接沿用了已安装的两份文件。从最早一套内容不同的候选包更新时，两种旧包都被拒绝。两组均核对了原有的草稿和模块文件，内容未变。这里的编号是主程序 SHA-256 的前八位。

切换版本会复用 Cargo 缓存。Lite 的两个 `.vmod` 在 `dist/modules`，版本化副本在 `dist`。详见 [Windows 构建](windows.md)。
