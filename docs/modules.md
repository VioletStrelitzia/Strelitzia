# Full、Lite 与离线模块

> 选择 MITNC-1.1 发行物时，下载文件名中含 `-MITNC-1.1-` 的包及配套校验清单。原标签与未加标记的旧包保留原许可。详见[发行说明](../DISTRIBUTION.md)。

日常的本地编辑、Markdown、中文字体、公式、Mermaid、数据视图、代码高亮、Git、搜索、TeX 与 PDF 都随主程序提供。TeX、PDF 文字层和 Git 的外部工具要求在两个版本中相同。Full 静态集成轨迹和 SSH。Lite 可以只启用其中一个，也可以两个都装。

## 0.2.4 分发大小

以下为本版实际文件大小，单位为 MiB。压缩包包含程序、说明、许可和示例。Lite 的两项可选模块单独提供。需要经常使用两项功能时，Full 占用的总安装空间更小。

| 平台与版本 | 主程序 | 压缩包 | 轨迹模块 | SSH 模块 |
|---|---:|---:|---:|---:|
| Linux Full | 47.59 | 16.41 | 内置 | 内置 |
| Linux Lite | 46.81 | 16.24 | 0.44 | 1.27 |
| Windows Full | 36.33 | 17.82 | 内置 | 内置 |
| Windows Lite | 35.78 | 17.65 | 0.37 | 1.02 |

## 安装和切换

1. 点击活动栏下方的「模块」，也可用 `Ctrl+Shift+M` 或设置中的“离线模块”打开侧栏。按当前操作系统下载或从离线介质复制对应的 `.vmod`。模块文件和 Lite 主程序须来自同一套构建。同版本、同摘要的已安装模块可继续用。更新后若显示缺少模块，请安装随本次主程序提供的包。早期候选包即使版本号相同，也可能采用不同的模块摘要。
2. 点文件夹图标选包，或按 `Ctrl+Alt+1` 粘贴轨迹包路径，`Ctrl+Alt+2` 粘贴 SSH 包路径。成功后可立即使用。打开的 JSON / JSONL 缓冲区会重新识别格式，系统保留正文、选区和撤销历史。从「远程」发起安装或启用时，成功后回到连接表单。SSH 仍需主动连接。
3. 电源图标切换启用状态。垃圾桶图标卸载。未加载的模块立即停用或删除。已加载的模块会留在当前进程以保护活动文档和传输，重启后停用或移除。如有多个窗口，请先保存并退出其他进程。

Linux 的本地操作也可通过命令行完成。Windows 解压 ZIP 后在程序目录用 `.\Violet.exe` 替换下列 `./violet-lite`，使用 Windows 模块包名。

~~~sh
./violet-lite --modules
./violet-lite --install-module trajectory /media/usb/Strelitzia-0.2.4-MITNC-1.1-linux-x64-lite-trajectory.vmod
./violet-lite --install-module ssh /media/usb/Strelitzia-0.2.4-MITNC-1.1-linux-x64-lite-ssh.vmod
./violet-lite --disable-module ssh
./violet-lite --enable-module ssh
./violet-lite --uninstall-module trajectory
~~~

解压 Linux 包后，内部可执行文件名统一为 `violet`。`--modules` 会检查已安装包的内容，`Invalid` 表示摘要不符。此时从同一套发行文件重新安装。没有模块时，Lite 仍可以按普通文本或结构化 JSON 阅读本地文件。

## 本地状态和版本

- Linux 使用 `$XDG_STATE_HOME/violet/modules/<版本>/`，未设置时使用 `~/.local/state/violet/modules/<版本>/`。Windows 使用 `%LOCALAPPDATA%\Violet\State\modules\<版本>\`。
- 只有选择安装时才读取外部包。构建 Lite 前先生成两个本地动态库，检查平台类型和长度，把最终文件的 BLAKE3 摘要分别编入主程序。安装和每个进程首次加载时都核对内容。发行目录的 SHA-256 清单可用于复制后的文件比对。匹配性校验以你持有的主程序为信任起点。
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
