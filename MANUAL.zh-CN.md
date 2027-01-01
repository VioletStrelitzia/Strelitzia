# Strelitzia 使用手册

[下载安装](#运行) · [阅读和编辑](#阅读和编辑) · [代码运行](#轻量代码编辑) · [工作表](#工作表与科学数据) · [电子书与批注](#电子书与阅读批注) · [设置和构建](#配置和构建)

**[下载 Strelitzia 0.2.7 r2](https://github.com/VioletStrelitzia/Strelitzia/releases/tag/v0.2.7)**。重构建包文件名带 `-r2-`，解压后可查 `README.txt`。按 `Ctrl+Shift+P` 搜索「关于」，可以核对版本号和 Full / Lite 标识。Linux 也可以在解压目录运行 `./violet --version`。

| 想完成的事 | 第一步 |
| --- | --- |
| 试用示例 | 首页「打开示例」有六份可编辑的文本副本，以及 EPUB、PDF 和 Excel 三份只读示例。 |
| 运行代码 | `Ctrl+F5` 检查工具并确认运行，`Ctrl+Alt+Enter` 聚焦输入行，回车发送。 |
| 管理模块 | 按 `Ctrl+Shift+M` 逐个启用语言，或拖入 `.vmod` 或完整的 `runners.zip`，确认后安装。 |
| 读书与批注 | 拖入 EPUB、传统 MOBI 或 PDF。按 `Ctrl+G` 跳转，`Ctrl+Alt+Y` 查看批注和导出入口。 |
| 处理表格 | CSV、TSV 可直接修改。Excel、ODS 和数组以只读方式打开，选区可转为 CSV 副本。 |

## 运行

**选版本。** Full 内置 [Agent 轨迹](#agent-轨迹)和 [SSH](#ssh-文件)。Lite 可用同一构建的原生模块单独补齐。两版共用配置和恢复稿，程序文件名仍沿用 Violet。第一次使用可以先点「打开示例」，试写笔记或运行 Python。

| 系统 | 第一次启动 |
| --- | --- |
| [Windows x64](docs/windows.md) | 运行安装包，或完整解压 ZIP，双击 `Violet.exe`。 |
| Linux x64 | 解压 tar.xz，进入 `Strelitzia` 目录，运行 `./violet`。需要应用菜单入口时执行 `./install-desktop.sh`。 |

[安装包和模块](https://github.com/VioletStrelitzia/Strelitzia#下载) · [校验下载文件](DISTRIBUTION.md#download-verification) · [阅读中文样书](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.7/Strelitzia-0.2.7-r2-Golden-angle-zh-CN.epub) · [从源码构建](#配置和构建)

**打开自己的文件。** 用 `Ctrl+O` 打开文件，`Ctrl+Shift+O` 添加工作目录。也可以同时拖入文件和目录，每次最多 32 项。文件打开为标签，目录加入工作区，重复路径自动去重。用 `Ctrl+P` 按名称找文件，输入 `>` 搜索命令。

**从终端启动。** 在 Linux 解压目录中可以传入多个路径，或在文件名后加上行号。

```sh
./violet /path/to/notes /path/to/code /path/to/code/main.rs:42
```

无参数启动会查找本地恢复稿。若当前目录就是程序所在目录，默认不展开该目录，可传入 `.` 显式打开。下文带 `./dist/violet` 的示例在源码仓库根目录执行，适用于已完成打包的本地构建。普通 Cargo 构建请改用 `./target/release/violet`。

[写作与跨文件替换](docs/workspace.md) · [离线模块](docs/modules.md) · [配置示例](docs/settings.example.toml) · [构建空间与恢复](docs/storage.md) · [性能记录](docs/performance.md) · [维护指南](docs/development.md)

## 阅读和编辑

![Strelitzia 深色界面中的中文笔记、公式、代码和大纲](docs/brand/desktop.png)

单击左上角的飞鹤或按 `F10` 可打开文件、编辑、视图、工作区及帮助菜单。左侧活动栏切换文件、搜索、Git 和远程，下面是模块与设置。点击当前工具可收起面板。`Ctrl+Shift+B` 在右侧打开大纲，`Ctrl+B` 控制左侧面板。

[空白页](docs/brand/home.png) · [文件名与正文](docs/brand/filenames.png) · [表格搜索](docs/brand/search.png) · [标签菜单](docs/brand/tabs.png) · [SSH 连接](docs/brand/connect.png)

**开发版的宽代码块**　在阅读和原位编辑模式下，较长的代码行和目录树保持原有换行与缩进。把鼠标放在代码块中，按住 `Shift` 滚动滚轮，或用触控板左右滑动。也可以拖动代码块下缘的横向滚动条。长代码块的滚动条会留在窗口可见范围内。其他代码块和正文保持原位。要折行查看整份源码，可按 `Ctrl+E` 进入源码模式，再按 `Alt+Z` 切换软换行。

**开发版的中文加粗**　例如 `**示例：如何读图？**接着看下文。` 中，问号和“接”之间无需空格。点击加粗内容可在原位编辑标记，复制和保存保留原文。在其他严格遵循 CommonMark 的工具中，可以把问号移到结束标记外，或在结束标记后加空格。

1. 打开项目里的 `docs/example/Gradient descent.md`，按 `Ctrl+E` 切换原位编辑和源码，按 `Ctrl+Shift+E` 切换只读阅读。`Alt+W` 切换自由宽度、860 px 专注栏和全宽。
2. 在文档中按住 `Ctrl` 单击“训练循环”，打开 `train.py` 第 6 行。`Alt+Left` 回原文，`Alt+Right` 前进。`Ctrl+Alt` 单击在另一栏打开。普通文件路径也支持 `:行号` 与 `#L行号`。
3. `Ctrl+P` 按文件名定位。输入 `>` 改搜命令。文件搜索先显示本次会话最近文件，再合并全局排序结果，可加 `:行号`。`Ctrl+Shift+F` 同时检索文件名和正文。选「文件名」只查名称，选「正文」只查内容。`Ctrl+Alt+F` 把范围限定到已打开的标签，正文包括未保存的修改。右键目录选择 `Find in folder` 可以限定搜索范围。`Ctrl+G` 在文本里跳到行号，在 0.2.7 的工作表、电子书和 PDF 中则跳到单元格、章节或页码。`Ctrl+Shift+P` 打开命令面板。
4. `Ctrl+F` 查找，`Ctrl+H` 替换。用上下键浏览匹配行，按 `Enter` 跳转。选中结果后，点击编辑区底部箭头或按 `F3` 和 `Shift+F3` 继续浏览。
5. `Alt` 单击增加光标，`Ctrl+D` 选择词或下一处同样文本。`Ctrl+S` 保存，`Ctrl+Shift+S` 另存为新文件，`Ctrl+W` 关闭标签。单击树中的文件临时预览，双击、点状态栏的「保留标签」或修改后保留标签。右键标签打开菜单，中键关闭。

| 操作 | 默认快捷键 |
| --- | --- |
| 工作区替换、在缓冲区应用所选 | `Ctrl+Shift+H`、`Ctrl+Enter`，之后手动保存 |
| 主菜单、当前文档菜单 | `F10`、`Shift+F10` |
| 全部保存 | `Ctrl+Alt+S` |
| 固定或取消固定标签、重开已关闭标签 | `Ctrl+Shift+I`、`Ctrl+Shift+Y` |
| 最近工作区、文档内存 | `Ctrl+Alt+P`、`Ctrl+Alt+M` |
| 任务勾选、表格插入行或列 | `Ctrl+Enter`、`Ctrl+Alt+Down`、`Ctrl+Alt+Right` |
| 查看反向链接、工作区符号 | `Ctrl+Shift+L`、`Ctrl+T` |
| 离线模块 | `Ctrl+Shift+M` |
| 分屏、合并并保留当前栏 | `Ctrl+\`、`Ctrl+Shift+\` |
| 切换标签 | `Ctrl+Tab`、`Ctrl+Shift+Tab` |
| 文件树、Git 状态、标题大纲 | `Ctrl+1`、`Ctrl+2`、`Ctrl+Shift+B` |
| 侧栏、沉浸模式 | `Ctrl+B`、`F11` |
| 切换主题、刷新文件树 | `Ctrl+Alt+T`、`F5` |
| 折叠或展开 | `Ctrl+Shift+[`，也可点源码行号 |
| 源码自动换行 | `Alt+Z` 或编辑区右上角的折行按钮 |
| 大文件分块翻页 | `Alt+PageUp`、`Alt+PageDown` |
| 添加 SSH 目录、跟随当前日志 | `Ctrl+Alt+O`、`Ctrl+Alt+L` |
| 暂停或继续跟随当前日志 | `Ctrl+Alt+Space` |
| 编译 TeX 或刷新 PDF、从源码定位 PDF | `Ctrl+Alt+B`、`Ctrl+Alt+J` |
| PDF 前后页、关闭预览 | `Ctrl+Alt+PageUp/PageDown`、`Ctrl+Alt+W` |

## Agent 轨迹

在 Full 或已安装轨迹模块的 Lite 中，`Ctrl+K` 支持 `role:assistant turn:2-5 error:no` 等组合筛选，`Ctrl+Enter` 保留全部匹配事件。`Ctrl+Alt+K` 查看统计和有明确关联的调用，`Ctrl+Shift+K` 对照最近另一份轨迹。命令 `trace-redact` 在新缓冲区生成只保留结构的 JSONL 副本。

可直接拖入 Codex 和 Claude Code 的 JSONL、DSH 的压缩会话、AGY 的完整转录、Kimi Code 的 wire 日志和 ZCode 的模型请求日志。还支持 ATIF、OpenAI 风格消息与工具调用、ShareGPT 和常见聊天数组。普通 JSON 保持原来的源码和结构视图。

[混合轨迹](docs/traces/mixed.png) · [工具调用与返回](docs/traces/tools.png) · [消息编辑](docs/traces/edit.png) · [原文分屏](docs/traces/split.png) · [选格式](docs/traces/schemas.png)

~~~sh
./dist/violet docs/traces/trajectory.json
./dist/violet docs/traces/rollout.jsonl
~~~

- 按上下键切换事件。点击“工具”筛选调用与结果，左右键在配对项间跳转。`Ctrl+K` 搜索解码后的消息和工具名，输入 `#7` 跳到第七项。
- 双击列表项或按 `Enter` 编辑消息。支持多行输入，`Ctrl+Enter` 应用，`Esc` 取消，`Ctrl+S` 保存。只替换所选字段的原文，保留其余 JSON 格式。工具内容只供阅读和编辑。
- 建议用副本修改真实记录。拖入本地 `*.jsonl.zst`、`*.jsonl.zstd` 或对应的 NDJSON 压缩文件时，Strelitzia 解压到内存，保存会提示另存为未压缩文件。Windows 版内置 Zstandard，Linux 版调用 `/usr/bin/zstd`。ZCode 会话库先用[离线导出工具](tools/export-zcode.py)从已关闭的数据库副本导出，详见[各客户端的打开方式](docs/trajectories.md#各客户端的打开方式)。
- `Ctrl+\` 同时打开原文和轨迹，`Ctrl+Shift+T` 选择解析规则或普通 JSON 树。可在用户设置中定义一套字段映射，再挂载到任意 JSON 或 JSONL 后缀。见[轨迹操作与自定义 schema](docs/trajectories.md)和[内置映射](assets/trajectories.toml)。

## 轻量代码编辑

### 第一次运行 Python

1. 在本机安装 Python 3.7 或更新版本，把解释器加入 `PATH` 后启动 Strelitzia。
2. 选择「打开示例 → Python」打开 `train.py`。按 `Ctrl+F5`，检查文件名和工具，首次使用可在确认框启用 Python 模块。示例会输出两行结果，对应两种学习率。
3. 按 `Ctrl+J` 收起或展开输出，`Shift+F5` 停止运行。只运行可信代码。未保存的改动从临时副本执行，原文件不会因此被写入。

模块页分别显示语言模块和本机工具。程序等待输入时，点击底部输入行或按 `Ctrl+Alt+Enter`，按回车发送。需要结束输入时点「EOF」。带箭头的诊断行可以跳回源码。详见[十种语言的工具要求与排错](docs/modules.md#按语言运行代码)。

### 定位与编辑

打开 [Python 示例](docs/code/measure.py)，按 `Ctrl+Shift+B` 查看类和函数，或按 `Ctrl+R` 输入符号名。代码导航复用 Tree-sitter 的语法树，适用于 Python、Rust、C、C++ 和 Bash。默认不启动语言服务器。按需运行 `language-definition` 可以查询用户明确配置的本地语言服务，详见[设置与工作范围](docs/workspace.md#代码)。

[代码大纲](docs/code/outline.png) · [文件内符号导航](docs/code/symbols.png)

| 操作 | 默认键位与范围 |
| --- | --- |
| 文件内符号 | `Ctrl+R` 搜索当前大纲，最多列出 4,096 个代码声明 |
| 查找声明 | `F12` 按当前标识符查找本文件最近的同名声明。无法区分所有同名作用域，也不跨文件解析引用 |
| 跨文件定位 | `Ctrl+T` 查看工作区符号，`Ctrl+F12` 查看同名声明候选，`Shift+F12` 按整词找引用位置 |
| 格式化 | 源码模式 `Ctrl+Alt+I` 处理选区或全文件。内置 JSON 格式化，代码按文件类型调用本地工具 |
| 补全 | `Alt+/` 读取光标附近单词与大纲，最多 128 个候选，Enter 确认 |
| 注释与缩进 | `Ctrl+/` 逐行切换注释，`Tab` 或 `Shift+Tab` 缩进或反缩进。一次最多 16,384 行，整次修改可一步撤销 |
| 括号 | 键入左括号可配对圆括号、方括号和花括号，选区会被包裹。`Ctrl+M` 优先按当前语法树跳转，缺少树时以最多 32 KiB 的字符扫描回退 |
| 语法提示 | `F8` 跳至 Tree-sitter 首个语法恢复位置。此提示不检查类型和编译结果 |

源码模式按附近文本推断制表符或空格缩进。Enter 按光标分别插入缩进，在成对括号内会给右括号另起一行。在设置顶层写入 `auto_pairs = false` 可关闭直接输入的括号配对。粘贴、输入法组合内容和 Markdown 正文沿用原来的输入行为。

## 表格和配置文件

以下操作适用于可编辑的文本表格和配置文件。只读 Excel 和数组请看[工作表与科学数据](#工作表与科学数据)。

从工作区搜索进入 CSV、TSV 时，在表格里高亮所在单元格和文字。已打开的文档保留当前视图。`F3` 和 `Shift+F3` 浏览命中，`Ctrl+Enter` 查看对应原文。结构化视图按 `Ctrl+H` 会先确认是否切到源码替换。

| 文件 | 打开时 | 可以做什么 |
| --- | --- | --- |
| [CSV](docs/data/observations.csv)、TSV、TAB | 表格 | 固定首行，按行列浏览，双击编辑单元格，自动处理分隔符和引号 |
| [JSON](docs/data/stations.json)、JSONC、JSONL、NDJSON | 源码 | 查看键、索引、值与类型，折叠对象或数组，逐项修改 |
| [TOML](docs/data/report.toml)、[YAML](docs/data/pipeline.yaml)、YML | 源码 | 浏览表、映射和列表，修改单个值，保留其他位置的注释、空格和字段顺序 |

[CSV 表格实测](docs/data/observations.png) · [JSON 双栏联动](docs/data/stations.png) · [TOML 分节](docs/data/report.png) · [YAML 映射与列表](docs/data/pipeline.png)

```sh
./dist/violet docs/data docs/data/observations.csv
./dist/violet docs/data/stations.json
```

- 在工作目录中按 `Ctrl+N` 可用文件名新建空表格或配置文件。输入内容后按 `Ctrl+E` 切换数据与源码，`Ctrl+Shift+E` 切换只读阅读，`Ctrl+\` 在右边打开互补视图。两栏共用内容和撤销历史。
- 方向键移动，表格中可用 `Tab`、`Shift+Tab` 跨行移动。结构树中左右键折叠、展开或进入父子项。按 `Ctrl+C` 复制当前值，`Ctrl+Enter` 在源码中选中对应片段。
- 双击或按 `Enter` 编辑单元格或简单值，回车应用，`Esc` 取消。配置文件按原语法输入，例如 JSON 字符串带双引号。多行值和复杂语法可直接在源码中编辑。按 `Ctrl+S` 保存，`Ctrl+Z` 撤销。
- 在 [settings.toml](docs/settings.example.toml) 的 `[formats]` 表中，可以给其他后缀挂载内置模板，指定分隔符、表头和默认视图。详见[模板、容量与回退](docs/data-views.md)。

## Mermaid 图表

打开 [Markdown 示例](docs/example/Diagrams.md) 或 [独立流程图](docs/example/Workspace.mmd)：

```sh
./dist/violet docs/example/Diagrams.md
./dist/violet docs/example/Workspace.mmd
```

- Markdown 识别 `mermaid`、`mmd` 围栏。原位编辑时单击图表可编辑源码，光标移出后恢复图表。按住 `Ctrl` 单击或在阅读模式单击可放大。
- 独立 `.mmd`、`.mermaid` 文件默认预览，`Ctrl+E` 切换源码。按 `Ctrl+\` 分屏，另一栏自动打开互补视图；源码和预览共用同一份文本，修改后停顿约 180 ms 再更新。保存不会添加 Markdown 围栏。
- 放大后滚轮或 `+`、`-` 缩放，拖动平移，`0` 适应窗口，`Esc` 返回。深浅主题使用独立配色，缩放停下后补绘可见区域。

流程图、时序图、饼图、状态图、类图、ER 图、思维导图、甘特图和 XY 柱线图均有实测样例。使用本地 Rust 渲染器，语法覆盖与 Mermaid JS 有差异。图表正文限制为 16 KiB、192 行，图模型限制为 128 个节点、256 条边及 32 个子图。未闭合、超限或渲染失败时显示源码。禁用初始化指令、节点链接和 SVG 外部图片。建议安装 Noto Sans CJK SC 以显示中文。

[深色阅读](docs/diagram-dark.png) · [浅色阅读](docs/diagram-light.png) · [原位编辑](docs/diagram-edit.png) · [独立文件分屏](docs/diagram-paired.png) · [窄分屏](docs/diagram-split.png) · [全窗](docs/diagram-fit.png) · [放大细节](docs/diagram-zoom.png) · [回退](docs/diagram-fallback.png) · [图表示例集](docs/diagram-gallery.png)

## Markdown 表格

在正文列表中按 `Enter` 续项，空项时退出。`Tab` 和 `Shift+Tab` 调整嵌套。任务行支持点击标记和 `Ctrl+Enter`。`[[笔记#标题|别名]]` 支持跳转，`Ctrl+Shift+L` 查回链，`broken-links` 查失效链接。文件树改名后可勾选更新引用。

打开[坐标与公式示例](docs/typography.md)，可以对照行内公式、列表、矩阵和含公式的表格。

阅读与原位编辑共用原生表格。各列按采样行中的文字、行内代码和公式宽度分配空间。公式加载完成后会更新列宽。长单元格独立折行，表头与正文共用列边界。窄分屏会收紧内边距，尽量保留完整的英文词和相邻标点。分隔行中的冒号可指定左对齐、居中或右对齐。支持粗体、行内代码、链接、公式、转义竖线和 `<br>` 换行。

原位编辑时可直接点击单元格中的文字。用方向键移入格式标记可编辑标记。`Ctrl+Alt+Down` 在下方插入行，`Ctrl+Alt+Right` 在右侧插入列，右键表格可插入或删除行列。超窄窗口可按住 `Shift` 滚轮横向浏览。复制、保存和撤销仍以原始 Markdown 为准。

[公式与表格示例](docs/typography.md)

## 工作区与 Git

`Ctrl+Shift+H` 打开工作区替换。在搜索栏用 `Alt+R` 切换正则，`Alt+I`、`Alt+E` 编辑文件筛选规则。勾选文件或匹配项后，`Ctrl+Enter` 只修改本地缓冲区。一份文件内的修改可以一次撤销。空替换会在整批删除前确认。`Ctrl+S` 保存当前文档，`Ctrl+Alt+S` 保存全部已修改文档。保存前会再检查磁盘变化。详见[搜索与预览的边界](docs/workspace.md#预览的边界)。

`Ctrl+Alt+D` 和 `Ctrl+Alt+Shift+D` 显示工作树与暂存区差异。在差异行按 `Enter` 跳回文件，点提交可查看当前文件的历史内容。本地保存冲突可打开磁盘副本对照。

右键单击目录可新建文件或文件夹、重命名、复制路径、刷新和删除空目录。文件菜单支持打开到另一栏。删除需要确认，直接删除且不进回收站。移除工作区根目录只移除侧栏入口。重命名不覆盖同名目标，带有未保存改动的文件和上级目录会受保护。

`Ctrl+2` 打开 Git 面板。多个本地目录属于同一仓库时合并状态查询。有上游分支时显示领先与落后数量，依据本机已有引用，不自动拉取。点击仓库名称可查看按拓扑排序的分支与合并历史，每页 100 个提交。状态和历史通过 Git CLI 查询，原生绘制的彩色分支线在翻页时保持位置。若下一页首个提交与预期不符，需重新打开仓库以刷新历史。当前支持最多 128 条并行分支线，未实现提交或推送。

## SSH 文件

从左侧「远程」、空白页「连接 SSH」、工作区菜单或 `Ctrl+Alt+O` 新建连接。填写 SSH 别名、用户名、端口和绝对目录，或粘贴 `ssh://user@host:port/path`。用户名、端口留空时由系统 OpenSSH 解析，目录留空时进入登录主目录。

可使用密钥、SSH Agent、私钥口令或密码。首次连接请先核对主机指纹。密码只用于当前交互，地址中不能包含密码。桌面登录需要能调用 `SSH_ASKPASS` 的 OpenSSH 客户端。命令行直接传入远程目录以及后台 Git 查询仍采用非交互方式。无参数启动不连接远端。详见[认证、最近连接与断线处理](docs/ssh.md)。

文件经 SFTP 读写，Git 查询需要远端有 Git 和命令执行权限。重新打开远程文件时可读取本地明文恢复稿。

保存前检查内容摘要，使用同目录临时文件和服务器的 POSIX 原子替换扩展。缺少扩展时拒绝覆盖。若替换回执丢失，下一次保存只重连核实，确认未应用后才允许再次提交。摘要核对与替换之间仍有并发写入的时间窗口。`F5` 可主动刷新。远端搜索跳过隐藏项及符号链接，逐层读取 `.gitignore`，每个根目录最多遍历 20,000 项，规则文件合计最多 1 MiB，远程正文单文件上限 4 MiB，单次查询合计 64 MiB。

`Ctrl+Alt+L` 在只读标签中跟随磁盘文件末尾 64 KiB。按 `Ctrl+Alt+Space` 或点击暂停按钮暂时固定内容，继续时读取最新尾部。隐藏标签停止安排新检查。本地文件变化由监听唤醒，另有 2 秒后备检查；远程文件空闲时检查间隔从 1 秒逐步增至 8 秒。若服务器时间戳精度不足，同长度改写可能要到下一次完整核验才显示（约 30 秒后首次轮询）。

`Ctrl+Alt+F` 使用发起搜索时的内存快照，不访问磁盘或重新连接远端。分块只读文件只搜已加载内容，最多展示 10,000 个匹配。输入含大写字母时区分大小写。

## 工作表与科学数据

打开首页「打开示例 → Excel」，或下载[黄金角工作簿](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.7/Strelitzia-0.2.7-r2-Angles.xlsx)。

1. 点击表名或按 `Ctrl+Shift+J`，输入 `Golden` 切到第二张表。按 `Ctrl+G`，输入 `C4`。底栏会显示缓存值 `275.016` 和公式 `=MOD((A4-1)*B4,360)`。
2. 回到第一张表，选中 `137.508`，点「仅看同值行」，可以比较四种不同的点数。点击「清除筛选」恢复原表。
3. 拖选 `A10:E13`，或先定位 `A10` 再用 `Shift` 加方向键扩选。`Ctrl+C` 复制多格文本，`Ctrl+Enter` 把这 4 行 5 列转为 CSV 草稿。
4. 双击草稿中的单元格修改，按回车应用。`Ctrl+Z` 撤销，`Ctrl+S` 另存。原工作簿始终只读。

没有多格选区时，创建副本会使用当前筛选结果或整张预览。遇到「部分预览」提示时，副本只含已读数据。格式、依赖和读取上限见[工作表与数组](docs/data-views.md)。

## 电子书与阅读批注

拖入[《叶片之间的黄金角》](docs/example/Spiral/Golden-angle.epub)试读。用左右方向键翻章，`Ctrl+Shift+B` 打开目录。`Ctrl+F` 搜索正文，`F3` 继续。CBZ 按图片文件名搜索。

| 操作 | 方法 |
| --- | --- |
| 高亮 | 选中文字或框选插图，按 `Ctrl+Alt+H`。 |
| 评论 | 按 `Ctrl+Alt+C`，回车换行，`Ctrl+Enter` 保存。无选区时，评论附在当前章节或页面。 |
| 回看 | `Ctrl+Alt+Y` 列出批注。点击摘录返回原处。 |
| 引用（开发版） | `Ctrl+Alt+U` 将摘录和来源插入对侧 Markdown。没有可编辑笔记时新建草稿。点击[操作说明](docs/reading.md#在笔记和原书间跳转)查看书库别名和回跳方法。 |
| 导出（0.2.6） | 在批注栏底部点「导出为 Markdown」，再按 `Ctrl+S` 保存草稿。 |

还可打开未加密的传统 MOBI 和 PalmDOC。点击章号或页码，也可以按 `Ctrl+G` 跳转。点击正文高亮可查看完整评论。批注单独保存在本机，换电脑前请参照[备份说明](docs/reading.md#批注保存在哪里)。

## TeX 与 PDF

从 0.2.7 起，独立 PDF 默认连续滚动。点击页码旁的「连续滚动」切回单页，选择会自动保存。连续模式下用 `PageUp`、`PageDown` 或空格按屏移动，用左右方向键逐页跳转。两页同时可见时可以在任一页添加批注，每个选区限于一页。

打开独立 PDF 后用 `Ctrl+F` 搜索文字，`Ctrl+Shift+B` 查看目录，`Ctrl+Alt+Q` 启用文字选择，拖选后 `Ctrl+C` 复制。文字层需要 PATH 中的 `pdftotext`，目录依赖 `mutool`，命名目标还需要 `pdfinfo`。仅处理 PDF 自带文字，按页匹配，扫描上限 2,048 页、512 条结果。Linux 的 TeX 错误提示带可解析的行号时可点击跳转。

Windows 版通过系统组件预览 PDF。独立 TeX 文件需先在外部编译，在源码中按 `Ctrl+Alt+B` 打开同目录的同名 PDF。Windows 版暂不提供内置编译和 SyncTeX。两种平台的 Markdown 公式均可离线排版。

在 Linux 上打开 [示例论文](docs/tex/paper.tex)，按 `Ctrl+Alt+B` 编译本地缓冲区。首次主动编译后，继续编辑会在停止输入 650 ms 后合并编译。编译过程使用 `latexmk`、TeX Live、Bubblewrap、`timeout` 和 `prlimit`。编译器只读挂载源文件所在目录，输出写入临时目录，禁用网络和 shell escape。设置 `tex_engine` 选择 `pdflatex`、`xelatex` 或 `lualatex`。

Linux 版的 PDF 预览依赖 Poppler 的 `pdfinfo` 和 `pdftocairo`。先显示当前页底图，放大后只为可见区域补绘高清细节。`Ctrl+Alt+0` 恢复适合页面的缩放比例。SyncTeX 需要 `synctex` 命令，`Ctrl+Alt+J` 从主文档定位到 PDF，点击 PDF 可反向定位。当前只同步主文件，未保存的子文件不会进入编译快照。

## 文档内查找与替换

默认按单行字面文本查找，区分大小写。查找或替换面板内，`Alt+C` 切换大小写匹配，`Alt+W` 切换整词匹配。选项在本次运行中保留。整词查找 `rate` 会跳过 `learning_rate`。结果列表按需显示上下文和行列号，分块只读文件仅查找当前页。

按 `Tab` 进入替换框，`Enter` 替换当前项，`Ctrl+Enter` 替换全部，`Ctrl+Z` 一次撤销。查询最长 4096 字节，单次替换写入的文本总量最多 16 MiB。匹配超过一万处时只列出前一万处，请缩小范围后再替换或跨列表循环跳转。文档已变化时需重新查找。

## 文件边界

- 支持 Markdown 中的标题、加粗、引用、代码块、表格、任务项、文件图片和数学公式。常用 `$...$`、`$$...$$` 以及单行 `\(...\)`、`\[...\]` 可渲染。行内公式按实际宽度排版，保留原文空格，折行时公式整体移动。遇到不支持的表达式时保留文本。没有浏览器、HTTP 图片下载和笔记库索引。
- 行内公式与正文共用基线，按正文字体的大写字母高度确定整条公式的字号。括号、逗号、上下标和字母保留 TeX 排版时的相对位置。分式、矩阵等较高的内容只撑开所在的折行。独立公式仍居中。
- 中文输入法输入的 `$P（x，y）$` 与 `$P(x,y)$` 显示相同。数学模式下的全角圆括号、方括号和逗号用对应的数学符号排版。普通文字、`\text{...}` 和源码保留原标点。保存时沿用输入的字符。
- Python、Rust、C、C++、Shell、TOML、YAML、常规小型 JSON 和 LaTeX 采用 Tree-sitter。大型 JSON、JSONC 与逐行 JSON 使用分块高亮。
- Markdown、代码、配置和普通文本在源码模式下默认随窗格宽度软换行。续行跟随原有缩进，列表对齐标记后的正文，缩进最多占可用宽度的 40%。软换行只改变显示，保留原始行号、复制内容和文件换行符。`Alt+Z` 或右上角折行按钮可单独切换当前窗格。要默认关闭，在 [settings.toml](docs/settings.example.toml) 顶层设置 `source_wrap = false`。
- 单行超过 16 KiB 时使用局部显示，保留横向滚动以限制排版开销。拖动底部滑块、单击轨道或按住 `Shift` 滚轮横向浏览，`Home` / `End` 定位行首和行尾。
- 普通文件超过 20 MiB 默认源码。普通文本和远程文件的编辑上限为 100 MiB，首块识别为轨迹的本地 JSON 或 JSONL 上限为 256 MiB。超限的未压缩文件使用 1 MiB 分块只读。滚动时按方向预取，最多保留相邻三块，连续浏览时行号跨页延续。可用 `Alt+PageUp/PageDown` 翻页，发现外部变化时用 `Ctrl+Alt+R` 重载。尚不支持直接定位到任意未读取的全局行号。超长单行按局部窗口加载。二进制或无效 UTF-8 保护性只读。支持本地 PNG、JPEG、WebP、GIF 首帧及基础 SVG 预览。
- 普通文件写回前检查内容摘要，在同目录写临时文件、同步并替换，保留权限、UTF-8 BOM 和既有换行符。符号链接解析到目标。硬链接、不可写文件不自动替换。外部冲突可取消、对照、重载、另存或确认覆盖。Windows 的同卷备份与错误恢复见[大文件保存说明](docs/windows.md#大文件保存与恢复)。请避免多个实例同时编辑同一文件。
- 本地文件保存期间仍可编辑。再次按 `Ctrl+S` 时，Strelitzia 记住最后一次按键时的内容，等上一次写入成功后核对磁盘摘要再保存。之后继续输入的内容仍会标为未保存。若其他程序在此期间修改了文件，Strelitzia 会重新检查磁盘内容，有本地改动时提示冲突。另存为和远程保存请等当前操作完成。
- Windows 恢复稿在 `%LOCALAPPDATA%\Violet\State`。Linux 恢复稿在 `$XDG_STATE_HOME/violet/`，未设置时位于 `~/.local/state/violet/`。快照为本地明文，只在编辑后异步写入。停止输入后通常约 1 至 2 秒，连续输入时约 5 秒一次。强制退出可能丢失最后一小段输入。重新打开对应文件或无参数启动可恢复，原文件仍需手动保存。

## 会话与缓存

Linux 调优版编辑折行源码时会在后台准备当前行光标后的部分字形。只使用已有线程，单批像素数据最多 128 KiB。没有准备好的字形仍按原路径绘制。需要对照时，可用 `VIOLET_GLYPH_OFFSETS=0` 启动程序。详见[长行输入测量与边界](docs/performance.md#长行编辑时的后台字形准备)。

直接打开单个本地文档时，读取与窗口初始化并行进行。表格和轨迹的索引在后台完成。修改文本、换用另一套轨迹规则或关闭标签时，过期的索引结果不能覆盖新内容。批量打开仍走常规文件队列，恢复会话时优先加载活动标签和草稿。

Markdown 默认正文 19 px，行高 1.68。正文中的行内代码使用正文的 82% 字号，表格内使用单元格字号的 90%。普通参数和版本号使用中性色，常见文件名及路径用灰绿色，以 `--` 加英文字母开头的选项用陶土色，文档链接用蓝色下划线。颜色仅根据显示文本判断，不查询文件系统。双向文字出现非顺序字形时沿用原生整行布局。

普通退出后，在状态目录的 `recent-workspaces-v1.json` 里保留最近 16 个本地工作目录，空白页显示前四项。点每项的关闭图标可从记录移除。最近连接独立保存。会话恢复、现有配置和恢复稿仍沿用 Violet 的目录及文件名。

Markdown 会跨文档记住最近选择的阅读模式或实时预览（`Ctrl+Shift+E`）。切换标签、打开其他文档和前进后退都沿用该偏好。正常退出时，偏好单独保存在状态目录的 `markdown-mode`，无需开启 `restore_session`。源码模式只属于当前文档，新建的未命名文档仍可直接输入。

在配置文件的顶层（放在 `[formats]`、`[fonts]` 和 `[keys]` 之前）设置 `restore_session = true`，正常退出后，下次无参数启动会恢复本地目录、标签顺序、活动文件、光标和阅读位置。默认关闭。指定文件或目录启动时直接打开参数指定的内容。已恢复的草稿优先显示；其余标签首次切入时才加载正文。`Ctrl+Alt+F` 只搜索已经加载的文本，查找尚未加载的标签内容可用工作区搜索。

会话文件为状态目录下的 `session-v1.toml`，存放本地路径和视图信息，不保存正文。最多保留 16 个目录、256 个标签，跳过临时预览、远程路径、未命名文件和日志跟随视图。可恢复两个本地窗格、分隔位置、折行和固定标签。撤销历史和大文件分块位置只在当前进程内有效。未保存内容由恢复稿单独保护。

`cache_mib = 32` 控制非活动文档解析结果和已解码媒体的共享预算（32–512 MiB）。`Ctrl+Alt+M` 可查看分项估算。文档按估算权重回收，媒体仍有独立上限。已加载的正文、撤销记录、可见窗格、驱动和 GPU 资源不在这项预算内。

## 配置和构建

已有发布源码和校验清单时，可直接按[在新目录复现发布程序](docs/storage.md#在新目录复现发布程序)核对裸程序、启动排序与离线模块。在项目根目录运行 `python3 -B tools/storage.py --overview` 可查看实际存储占用，不会删除文件。

Linux 在检测到可访问的 Intel 核显主显示设备及对应 Vulkan 驱动时，优先用核显，跳过多余的 EGL 驱动初始化。glibc 确认单线程且未检测到预加载或审计库时，启动阶段直接在当前进程设置加载选项。其他情况保留原来的重执行路径，可设置 `VIOLET_GPU_REEXEC=1` 复测。窗口创建失败后自动按系统方式重试一次。已有独显、其他 Vulkan 驱动或软件渲染设置时保留对应选择。可用 `VIOLET_GPU=system ./dist/violet` 关闭优化，`VIOLET_TRACE=1` 查看实际选卡和启动各阶段。不会修改系统图形配置。

点击左侧活动栏底部或标题栏右上角的 **设置 / Settings** 齿轮，或按 `Ctrl+,`，第一行就能在 **中文 / English** 之间切换。也可用 `Ctrl+Shift+P` 搜索“语言”“中文”“设置”或 `English`。面板内用上下键选择设置、左右键切换选项、`Esc` 关闭。语言、主题和阅读宽度即时生效并自动保存；启动时恢复上次会话只影响无参数启动。标题栏主题按钮和 `Alt+W` 也会记住选择。

面板底部的 **打开 settings.toml** 可编辑字体、快捷键等[高级设置](docs/settings.example.toml)，手动修改后重启生效。Windows 配置位于 `%APPDATA%\Violet\settings.toml`。Linux 配置位于 `$XDG_CONFIG_HOME/violet/settings.toml`，默认 `~/.config/violet/settings.toml`。切换偏好只更新对应顶层键。若配置有误、受保护或有未保存编辑，面板会提示原因，修正后重新点选即可。系统对话框及外部工具诊断沿用其自身语言。主题参数位于 `assets/themes/`，更改内置颜色后需要重新构建。

单文件程序内含图标、用于界面标签的 `Violet UI SC` 和 `Violet Sans SC` 常规体（Noto Sans CJK SC 2.004 的横排子集，33,638 个 Unicode 码位）。不需要另外安装中文字体。界面、代码和表格优先用配置的主字体，缺字时回退到内嵌字库；正文还会优先选用已安装的 Noto Serif SC 或 Noto Serif CJK SC。可在 `[fonts]` 下设置 `serif = "Violet Sans SC"` 直接使用内嵌无衬线字体。Mermaid 的文字由内嵌字体绘制。未打包 Anthropic 字体、输入法或 TeX 字库；其他字重、未覆盖的罕见字及其他文字仍取决于系统字体。

[中文文档实测](docs/chinese.png) · [命令面板](docs/chinese-commands.png) · [字体授权](assets/fonts/OFL.txt)。`./dist/violet --font-license` 可查看随程序分发的授权。正常构建直接使用仓库中的字体文件。仅重新制作字库时需要 Debian `fonts-noto-cjk` 和 FontTools 4.60.1，运行 `python3 tools/subset-font.py`。`sh tools/smoke fonts` 在隔离桌面和仅有 DejaVu 的字体环境下测试双语命令及临时文件操作，需要 `xclip`、Fontconfig 和 ImageMagick。

### 首次构建

Windows 请使用[专用构建脚本](docs/windows.md#从源码构建)。Linux 需要 Rust 1.100+、C/C++ 工具链、pkg-config、Fontconfig、XKB、Wayland 和 XCB 开发文件，以及可用的 Vulkan 或 OpenGL 驱动。安装 Git 可启用仓库状态。

在新克隆的源码目录中运行以下命令。首次构建需要获取锁定依赖。

```sh
cargo build --release --locked -p violet-app
./target/release/violet 'docs/example/Gradient descent.md'
```

### 离线验证与打包

依赖已缓存时，可用 `sh tools/cargo-local test --workspace --release --locked --offline` 运行测试。要核对完整的发行目录，用与该版本对应的源码运行 `python3 -B tools/verify-release.py dist`。只下载了部分文件时，按[下载校验说明](DISTRIBUTION.md#download-verification)核对对应的 SHA-256 即可。

`sh tools/verify` 离线测试并普通链接。发布构建区分[交互热路径](tools/interactive.toml)和低频依赖的优化级别。加入 [Tree-sitter 稠密表分块](tools/grammar_tables.py)、[Rope 叶节点复用](tools/rope_profile.py)、[表面配置复用](tools/surface.patch)和[可选首帧呈现观测](tools/first-frame.patch)。Full 为默认版本，Lite 和两份配套离线包使用 `VIOLET_EDITION=lite sh tools/verify packed`。两版都完成后用 `python3 -B tools/package-linux.py` 生成版本化归档和校验清单。

`sh tools/verify packed` 启用 ELF 相对重定位压缩，链接器和目标系统加载器需支持该格式。0.2.7 使用普通打包链接。0.2.0 的历史发行版还按启动轨迹排列函数，`sh tools/verify profiled PROFILE` 会核对实际链接顺序。两种发行构建会在链接及顺序校验后，将静态符号保存到 `target/release/violet.debug`，剥离 `target/release/violet`，并把不含 sidecar 的单文件复制到 `dist/violet`。需要 GDB 函数符号时，使用 `target/release/violet` 并让 sidecar 留在同目录。当前 release profile 不含源码行调试信息。该步骤需要 GNU binutils 和 GNU coreutils。采集与对照步骤见下方测量记录。

Linux 发布脚本会把最终程序按 4 KiB 分块写进临时目录，核对内容后再原子替换 `dist/violet`。本机实测这能减少刚发布时映入进程的程序页。它不改变可执行文件的字节，复制到其他位置或重新读盘后，驻留量会随内核和文件系统变化。

为降低启动开销，Linux 发行版将系统字体元数据缓存到 `$XDG_CACHE_HOME/violet/font-catalog-v1`，默认位于 `~/.cache/violet/`。字体目录、文件身份或修改时间变化会触发刷新。禁用可设 `VIOLET_FONT_CACHE=0`。界面子集由 [ui-font.py](tools/ui-font.py) 从内嵌字库生成。构建使用现有文件，无需安装 FontTools。

切换标签时，当前窗格可以复用字形和样式完全相同的行排版。连续使用键盘切换时，Strelitzia 会利用空闲缓存预备紧邻的一个 Markdown 标签。只处理已经加载、未修改且不超过 768 KiB 的文本，不会提前打开未加载的会话标签或发起网络访问。

Linux 发行构建（`packed`、`profiled`）默认使用[图形与文字补丁](tools/gpui.patch)，将框架工作线程限制在 2 至 4 个，让字体发现与开窗并行，按需加载字重，使用锁定版本的 Naga 在构建时校验并编译内置 Vulkan 着色器，按实际需求扩展 Vulkan 命令缓冲池，并省去界面未使用的图片解码器。需 Python 3.12+、支持 `node:zlib.crc32` 的 Node.js、patch 和已缓存的 Cargo 依赖包。`tools/gpui.py` 按 Cargo.lock 校验 GPUI、Linux 平台、WGPU 渲染器、cosmic-text、fontdb、wgpu-core 和 wgpu-hal 源包，在 target/gpui 下解包并生成独立锁文件。需要比较运行时编译路径时可以设置 `VIOLET_RUNTIME_WGSL=1`。非 Vulkan 后端和不支持直通着色器的设备继续用 WGSL。普通 Cargo 构建沿用原版 GPUI，`VIOLET_TUNED_GPUI=0 sh tools/verify packed` 可单独关闭补丁。

Linux 发行构建按绘制需求建立 Vulkan 管线。在支持预编译着色器的多核环境中，默认用已有的后台线程提前准备一条矩形绘制管线。设置 `VIOLET_PIPELINE_PREPARE=0` 可关闭这项预备工作。WGPU 在首次创建间接调用缓冲区时准备相应校验资源，初始化失败会拒绝创建缓冲区。可用 [Vulkan 离屏测试](crates/violet-app/tests/indirect.rs)检查普通与间接绘制、计算派发和结果回读。

在 Linux x86-64 环境可用 [train-linux.py](tools/train-linux.py) 串起一次完整训练，需要 Valgrind 的 Callgrind、Weston、Xvfb 和可用的图形驱动。默认先检查三次链接结果，在 `target/bench-*/training.json` 记录程序和代码段的摘要。只有显式加 `--publish` 才会更新 `dist`。`--native-order` 可另试基于两份相同文件驻留页的[补充排序](tools/native_order.py)，它会增加一次链接，当前发行版没有启用。下面的两次构建共用 Cargo 缓存，按顺序运行。

~~~sh
VIOLET_GL=1 python3 -B tools/train-linux.py --edition full --publish
VIOLET_GL=1 python3 -B tools/train-linux.py --edition lite --publish
python3 -B tools/package-linux.py
~~~

手动训练前使用 `VIOLET_PUBLISH=0 sh tools/verify packed` 保留已安装版本。源码、工具链、构建参数或补丁发生变化时要重新训练。排序脚本会校验采集时的程序摘要，主程序已剥离时通过构建 ID 和 GNU debug link 校验码读取对应的符号文件。通过验证后才会替换发行文件。

Linux 发行构建会复用[字体、样式、文字和方向都相同的短片段](tools/word_cache.rs)。缓存最多保留 256 项，字体库变化时清空。源码续行共用原始字形位置。表格里位置、裁剪和排版都没变的左对齐单行单元格可以复用上一帧的文字，选区与光标独立重绘。`sh tools/smoke reuse` 对照开关缓存时的窗口像素。

Linux x86-64 的启动训练会把程序入口和启动时共用的函数集中排列，再按测试进程实际用过的程序文件页补充[预读范围](tools/startup-pages.mjs)。缺少页信息时仍可只做函数排序。发行版一次查询已排序启动代码区的页驻留情况，超过一半页面未缓存时才向内核提出最多 14 MiB 的程序文件预读请求。禁用可设 `VIOLET_READAHEAD=0`。字体目录、GPU 驱动、工作区和文档各有自己的缓存。

详见 [实际测量与复测](docs/performance.md)。
