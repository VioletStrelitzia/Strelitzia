# Full、Lite 与离线模块

> 0.2.5 使用 MITNC-1.1。选择 0.1.0 至 0.2.4 的历史发行物时，文件名中含 `-MITNC-1.1-` 的包使用新许可，原标签与原包保留原许可。详见[发行说明](../DISTRIBUTION.md)。

日常的本地编辑、Markdown、中文字体、公式、Mermaid、数据视图、代码高亮、Git、搜索、TeX 与 PDF 都随主程序提供。TeX、PDF 文字层和 Git 的外部工具要求在两个版本中相同。Full 静态集成轨迹和 SSH。Lite 可以只启用其中一个，也可以两个都装。

## 按语言运行代码

![在 Strelitzia 中运行黄金角示例并查看结果](brand/code-screen.png)

可下载[图中的 Python 示例](example/Spiral/angles.py)试跑。它只向控制台输出黄金角和前五片叶子的坐标。

**0.2.6 预览**　首页有「模块与运行环境」入口。当前文件使用的语言排在最前面。面板分别显示模块状态和 PATH 中找到的命令，悬停可看路径。检测只确认命令是否存在，不执行工具或判断版本。更换环境后可刷新，更改 PATH 后请重新启动应用。

打开本地源文件，点击右上角「运行」或按 `Ctrl+F5`。第一次可以在确认框里启用对应模块。也可按 `Ctrl+Shift+M` 在「运行代码」下逐项安装、停用、启用或卸载。Full 和 Lite 的语言模块相同，默认都未安装。首次运行会显示文件名、工具的实际位置和运行方式，默认选中取消。缺少工具时不会安装或执行代码。文件和保存状态没有变化时，输出面板提供「重新运行」。修改内容后需重新确认。

已经保存的文件在源文件所在目录执行，启动前复核磁盘内容。未保存的改动使用临时副本，程序仍以原目录为工作目录，依赖源文件物理位置的相对导入可能有区别。首页的 Python 示例会在独立临时目录里运行。支持单文件程序，输入文件上限为 8 MiB。远程、只读、冲突、分块浏览和正在保存的文件不执行。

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

工具需在启动 Strelitzia 时就可从 PATH 中的绝对目录找到。Windows 使用对应的 .exe。程序不会为你安装运行时，也不会读取项目中的启动命令。**只运行自己信任的程序和项目**，它们能以你的权限访问本机和环境变量，语言工具自身也可能读写缓存或访问网络。

- 窗口底部可查看输出、标准错误和退出码。按 `Ctrl+J` 收起或展开。点击底部输入行或按 `Ctrl+Alt+Enter`，回车发送一行，可连续输入，单行最多 8 KiB。「EOF」结束输入。带箭头的诊断行可跳回同一版本的源码，输出内容不能指定要打开的其他路径。此面板适合普通控制台程序，不模拟交互式终端。
- `Shift+F5` 停止当前运行。每个窗口一次只运行一个程序。编译失败不会启动目标文件。编译和运行共享 120 秒与 256 KiB 输出上限，达到保护条件时会停止。显示最多 4,096 行。编译产物和副本在任务结束时清理。
- 0.2.6 可以拖入单个 `.vmod` 或 `runners.zip`，也可点「打开离线包」。校验后点击「安装」或「补齐语言模块」。补装只处理缺少的语言，保留主动停用的模块。直接打开文件不会执行其中的内容。
- 0.2.5 可按需解压 [Strelitzia-0.2.5-runners.zip](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-runners.zip)，单独选择要安装的文件。也可从程序内直接启用。[语言包目录](../crates/violet-modules/runners)里的每份 `.vmod` 只定义工具与固定参数。程序内含相同的离线包，按内容摘要独立安装在 `modules/runners`。安装时和运行前都核对字节，拒绝改写或错配的包。解释器直接接收参数和路径，不用 shell 拼接命令。切换模块状态不会中断正在运行的程序。

```sh
./violet --modules
./violet --install-module python
./violet --install-module cpp /path/to/Strelitzia-0.2.5-runner-cpp.vmod
./violet --disable-module python
./violet --enable-module python
./violet --uninstall-module cpp
```

## 0.2.6 本地预览包

两种版本均包含试读、Excel 和 PDF 示例。Linux 的便携包是 tar.xz，Windows 的便携包是 ZIP。表中使用 MiB，单文件大小取自实际构建，未计可选外部工具。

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

## 安装和切换轨迹与 SSH

1. 点击活动栏下方的「模块」，也可用 `Ctrl+Shift+M` 或设置中的“离线模块”打开侧栏。按当前操作系统下载或从离线介质复制对应的 `.vmod`。模块文件和 Lite 主程序须来自同一套构建。同版本、同摘要的已安装模块可继续用。更新后若显示缺少模块，请安装随本次主程序提供的包。早期候选包即使版本号相同，也可能采用不同的模块摘要。
2. 点文件夹图标选包，或按 `Ctrl+Alt+1` 粘贴轨迹包路径，`Ctrl+Alt+2` 粘贴 SSH 包路径。成功后可立即使用。打开的 JSON / JSONL 缓冲区会重新识别格式，系统保留正文、选区和撤销历史。从「远程」发起安装或启用时，成功后回到连接表单。SSH 仍需主动连接。
3. 电源图标切换启用状态。垃圾桶图标卸载。未加载的模块立即停用或删除。已加载的模块会留在当前进程以保护活动文档和传输，重启后停用或移除。如有多个窗口，请先保存并退出其他进程。

Linux 的本地操作也可通过命令行完成。Windows 解压 ZIP 后在程序目录用 `.\Violet.exe` 替换下列 `./violet`，使用 Windows 模块包名。

~~~sh
./violet --modules
./violet --install-module trajectory /media/usb/Strelitzia-0.2.6-linux-x64-lite-trajectory.vmod
./violet --install-module ssh /media/usb/Strelitzia-0.2.6-linux-x64-lite-ssh.vmod
./violet --disable-module ssh
./violet --enable-module ssh
./violet --uninstall-module trajectory
~~~

解压 Linux 包后，内部可执行文件名统一为 `violet`。`--modules` 会检查已安装包的内容，`Invalid` 表示摘要不符。此时从同一套发行文件重新安装。没有模块时，Lite 仍可以按普通文本或结构化 JSON 阅读本地文件。

## 本地状态和版本

- Linux 使用 `$XDG_STATE_HOME/violet/modules/<版本>/`，未设置时使用 `~/.local/state/violet/modules/<版本>/`。Windows 使用 `%LOCALAPPDATA%\Violet\State\modules\<版本>\`。
- 用户主动打开或选择外部包时读取并校验，确认安装后才写入模块目录。构建 Lite 前先生成两个本地动态库，检查平台类型和长度，把最终文件的 BLAKE3 摘要分别编入主程序。安装和每个进程首次加载时都核对内容。发行目录的 SHA-256 清单可用于复制后的文件比对。匹配性校验以你持有的主程序为信任起点。
- 每个版本和摘要使用独立文件名。切换主程序后若提示未安装，请选择新版本配套包。升级不同版本的主程序不会删除旧版本的模块，旧包不会自动进入新进程。卸载应用时保留个人设置、草稿和模块目录。
- 工作区里的库、脚本、同名模块、轨迹内容和仓库配置不会被当作插件发现。模块拥有与 Strelitzia 相同的本地进程权限。首版只接受内嵌摘要对应的构建产物，没有后台服务或在线下载器。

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
