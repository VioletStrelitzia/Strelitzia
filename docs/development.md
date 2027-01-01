# 维护 Strelitzia

[技术手册](README.md) · [日常验证](engineering/development.md) · [研究与证据](engineering/research.md)

## 从问题定位到代码

| 现象 | 首先检查 | 关联检查 |
| --- | --- | --- |
| 引用跳错窗格、跨库无法定位 | [路径和别名](../crates/violet-workbench/src/citation.rs)、[窗口路由](../crates/violet-app/src/reading/citation.rs) | [使用说明](reading.md#在笔记和原书间跳转)、[阅读模型](internals/reading.md) |
| 放大后出现空白、页图不释放 | [预读策略](../crates/violet-reader/src/viewport.rs)、[像素表示](../crates/violet-app/src/tex/surface.rs) | [裁剪实验](research/rendering.md)、[阅读器检查](../tools/lab/desktop.py) |
| Markdown 语法或大文档窗口错位 | [公共事件](../crates/violet-markdown/src/lib.rs)、[原生扫描](../crates/violet-markdown-native/src/lib.rs)、[位置映射](../crates/violet-document/src/windowed.rs) | [四路差分](research/markdown-validation.md)、[编辑与视口](engineering/testing.md#markdown-原生内核) |
| 选区、中文输入或撤销偏移 | [编辑内核](../crates/violet-core/src/lib.rs)、[平台输入](../crates/violet-app/src/input.rs) | [输入法](../tools/ime.mjs)、[保存](../tools/save.mjs) |
| 搜到旧文本、替换中有文件过期 | [搜索范围](../crates/violet-workspace/src/review.rs)、[后台准备](../crates/violet-workspace/src/review/changes.rs)、[窗口提交](../crates/violet-app/src/review.rs) | [事务测试](../crates/violet-workspace/src/review/tests.rs)、[界面恢复](../tools/search.mjs)、[大目录](../benchmarks/workspace.mjs) |
| 笔记链接、表格、代码符号错误 | [笔记目标](../crates/violet-document/src/notes.rs)、[写作命令](../crates/violet-document/src/writing.rs)、[代码投影](../crates/violet-document/src/code.rs) | [日常操作](../tools/daily.mjs)、[写作](../tools/authoring.mjs)、[代码](../tools/code.mjs) |
| 数学排版、折行或点击位置不一致 | [公式](../crates/violet-document/src/math.rs)、[行内排版](../crates/violet-editor/src/viewport/inline.rs)、[像素覆盖](../crates/violet-editor/src/media/coverage.rs) | [几何参考](typography.md)、[画面对照](../tools/paint-reuse.mjs) |
| 长会话漏掉事件、字段修改后顺序变化 | [映射](../crates/violet-records/src/mapping.rs)、[格式](../crates/violet-records/src/schema.rs)、[窗口](../crates/violet-app/src/trajectory.rs) | [轨迹](../tools/trajectory.mjs)、[支持范围](trajectories.md) |
| 代码无法运行、输入或跳转到诊断行 | [工具探测](../crates/violet-app/src/modules/packages.rs)、[运行控制](../crates/violet-app/src/run.rs)、[进程与管道](../crates/violet-app/src/run/process.rs) | [执行测试](../crates/violet-app/src/run/tests.rs)、[工具要求](modules.md#按语言运行代码) |
| 电子书分段、PDF 选区或批注回跳异常 | [书籍模型](../crates/violet-document/src/book.rs)、[PDF 文字行](../crates/violet-app/src/tex/text.rs)、[批注](../crates/violet-app/src/reading/notes.rs) | [阅读样本测试](../crates/violet-document/src/book/tests.rs)、[批注存储](../crates/violet-app/src/reading/storage.rs) |
| Excel 切表、数组维度或 CSV 选区错误 | [工作表解析](../crates/violet-document/src/sheets.rs)、[窗口与任务](../crates/violet-app/src/sheets.rs)、[可选读取器](../crates/violet-app/src/sheets/preview.py) | [样本与边界测试](../crates/violet-document/src/sheets/tests.rs)、[数据视图](data-views.md) |
| 模块安装或升级失败 | [接口与加载](../crates/violet-modules/src/lib.rs)、[轨迹模块](../modules/trajectory/src/lib.rs)、[SSH 模块](../modules/ssh/src/lib.rs) | [安装状态](../tools/offline.mjs)、[升级与草稿](../tools/test-module-upgrade.py) |
| 空窗内存或长时间使用后驻留增加 | [保留和回收](../crates/violet-app/src/residency.rs)、[后台队列](../crates/violet-app/src/jobs/queue.rs) | [长期编辑](../benchmarks/soak.mjs)、[外部采样](../benchmarks/residency.mjs) |

## 窗口、导航与认证

- [布局](../crates/violet-app/src/workbench.rs)按窗口宽度、活动面板和分屏计算可用区域。标题、标签、侧栏、状态和大纲保持独立的 GPUI 视图。命令定义、快捷键和可用条件在[命令目录](../crates/violet-app/src/commands/catalog.rs)中统一维护。
- [导航意图](../crates/violet-app/src/tabs.rs)区分普通打开、打开到源码行、搜索命中和恢复历史。搜索保留带版本的字节区间，异步读取完成时同时核对请求、查询和目标窗格。数据视图从[源文本片段](../crates/violet-document/src/data/excerpt.rs)得到显示值和命中位置，再按[字形边界](../crates/violet-editor/src/viewport/data/labels.rs)裁剪。
- [远程面板](../crates/violet-app/src/ui/remote.rs)显示连接参数、最近记录与认证提示。密码输入和普通表单分开，只有[当前认证请求](../crates/violet-app/src/remote/askpass.rs)可以接收回答。客户端在 GUI 初始化前识别一次性助手调用，后台请求不能自行创建该通道。
- 工作区前后台文件队列各自运行，复用按 SSH 身份分组的会话锁。每次连接先验证目录列表，完成后才登记工作区和最近连接。Lite 的传输对象由模块持有。跨线程移动的必要条件是原生会话满足 `Send` 且主程序在每一端点上独占调用。
- [品牌资源](brand.md)和[SSH 使用说明](ssh.md)涵盖发布资源、交互入口与安全边界。自 0.2.1 起对外使用 Strelitzia，兼容命令、应用 ID、安装位置、配置与草稿路径保留旧名称。

## 0.2.7 同版本重打包

K1-A 与 B3+ 改动的是图标和紧凑标题栏。为保留原版下载与校验记录，程序和模块接口继续用 0.2.7，打包工具从 [release_id.py](../tools/release_id.py) 取 `-r2-` 文件名前缀。首发标签仍指向原提交，重打包使用[独立源码快照与校验清单](../SOURCE.md)。

Lite 的信任判断依赖编译时内嵌的模块摘要。即使源码不变，重新链接也可能产生不同字节，导致原有模块无法识别。此次先确认模块实现、接口和锁文件未变，再用 `VIOLET_REPACK_MODULES` 指向首发附件所在目录。[打包脚本](../tools/modules.py) 逐一核对四份原件的 SHA-256。只有校验成功，才把原件交给原有的构建流程。运行时不增加兼容白名单。自行编译时无需设置该变量，Lite 会使用本次编译的模块。

## 更新图标

直接构建软件使用仓库中的 SVG、ICO 和图标字体，无需安装图形制作工具。

- 修改[标准飞鹤](../assets/brand/strelitzia.svg)或[小尺寸飞鹤](../assets/brand/strelitzia-small.svg)后，运行 `sh tools/brand.sh`。它使用 Inkscape、ImageMagick 和 Node.js 生成桌面图标、横向字标、预览和四张工作区布局稿。剪纸稿由 K1-A 的尾羽、躯干、尖羽、主翼合成，去掉高光和内部折痕。主图的路径顺序用于提取四个轮廓，更改时检查 [生成脚本](../tools/brand-preview.mjs) 和 [剪纸对照](brand/paper-crane.png)。
- 修改[功能图标](../assets/brand/controls.svg)时，每个组的 `id` 对应一个 Rust 枚举名。只在组上设置整张图中的平移位置，内部路径采用 24 × 24 局部坐标。运行 `python3 -B tools/compile-icons.py` 重建字体和[字符映射](../crates/violet-app/src/icons.rs)，再运行 `sh tools/brand.sh` 更新预览。仅核对生成结果时使用 `--check`。本次使用 Inkscape 1.4.3 和 FontTools 4.68.0。
- B3+ 简标用于紧凑标题栏。修改 `assets/brand/strelitzia-b3-*.svg` 时，保持深浅色、单色和横向组合的两条路径一致，并更新 [双标样张](brand/dual-marks.png)。窗口跨过 890 逻辑像素和切换主题时应检查缓存是否正确刷新。
- [飞鹤的绘制](../crates/violet-app/src/ui/frame.rs)按实际像素尺寸缓存到可见元素。切换显示器后按新尺寸绘制，[生成位图时](../crates/violet-editor/src/media.rs)先处理透明边缘再缩小，避免重复乘透明度。
- GPUI 在 Linux 上用小写 m 的字宽检验主字体。生成器保留这一度量字形和空格，避免图标落入其他字体的私用区。图标与文字采用不同字体，避免修改全局字体回退规则。
- `tools/verify-release.py` 将品牌包内的 K1-A 标准标识和小图、B3+ 深浅色稿与功能图标字体同两平台的程序逐项核对，并对照 Windows 主程序和安装器的九个 ICO 图像。

## 编辑入口和保存

- [命令表](../crates/violet-app/src/commands/catalog.rs)提供显示名、别名、快捷键与可用条件。[文档菜单](../crates/violet-app/src/ui/menu/editor.rs)打开时记录窗格和文档版本，点击前核对。右键不触发左键打开链接或切换任务的动作。
- [普通单行输入框](../crates/violet-app/src/ui/fields.rs)保存实际绘制的文本布局和横向滚动位置。每个会遮挡主窗口命中区的浮层都要处理自己输入框的拖动与释放。SSH 认证输入仍使用独立通道。
- [另存和改名](../crates/violet-app/src/tree_actions.rs)会保留相同格式的当前文档模型。旧路径下仍在排队或运行的解析需要重新调度。改成其他格式时更新解析类型和轨迹映射，回到通用源码视图。
- [保存队列](../crates/violet-app/src/commands/save_all.rs)固定本次请求涉及的路径、文档实例和编辑序列。只有本次写入已确认且文档仍是同一版本，才推进下一个文件。另存为请求携带本批编号，避免取消后延迟返回的系统对话框写入文件。

## 文件名和正文

[工作区匹配器](../crates/violet-workspace/src/review.rs)在同一遍目录访问中先匹配文件名，再按需读取正文。文件名命中只保存路径和可显示的片段，没有正文位置。两类结果使用不同的批次，分别检查取消和上限。只搜名称时跳过正文快照和正文读取。

[结果列表](../crates/violet-app/src/review/results.rs)把文件名放在正文行之前，键盘选择记录结果类型和索引。文件名走[普通打开](../crates/violet-app/src/review/search.rs)，正文走带版本的位置跳转。构造替换集时只接收正文结果。

[文件名搜索专项用例](../crates/violet-workspace/src/review/tests/filenames.rs)覆盖可见标签名、未保存文本、空文件、非文本和大文件、过滤与重复根目录、替换范围、任务取消和正文上限。可在本地运行 `sh tools/cargo-local test --locked --offline --release -p violet-workspace --lib --no-default-features review::tests::filenames::`。

## 一次替换的边界

1. `snapshot_for_search` 借助 Rope 快照固定已打开文档的文本、版本和写入资格。工作区遍历使用同一条路径对应的内存内容。磁盘文件和缓冲区都提供 `Source`。`Location` 持有共享的来源和原文的字节区间。行列供显示，不能反过来替代字节区间。
2. `SearchHit` 保存局部预览、替换文本和勾选状态。结果分批交还窗口，过期查询用编号和取消标志丢弃。预览可以截短，实际替换始终使用原文范围。
3. `ChangeSet::selected` 仅收集勾选项。`stage` 在后台检查磁盘与打开状态，构造每个文件的编辑。发现任一所选文件不可修改或已变化时，窗口收到整批失败。
4. `commit_review` 在同一次前台回调里检查所有文件是否仍是预期的版本、当前输入法组合是否结束、是否正在进行其他操作。全部通过后才更新标签和缓冲区。每份文档的全部替换只增加一次撤销。撤销与保存的操作单位都是一份文档。
5. [手动保存](../crates/violet-app/src/jobs/saving.rs)独立检测磁盘冲突。[恢复稿](../crates/violet-workspace/src/storage.rs)使用单独的状态目录。不可根据后台已经完成预览断定后续保存一定成功。

搜索和恢复的回归检查应保留已经修改且尚未保存的文档、BOM、CRLF、中文、表情、同一行多个命中，以及输入法组合中途取消的情形。涉及用户数据时只在私有副本上写入，检查原始身份和字节，不向报告写入会话正文。

## 日常小步验证

只选和改动有关的一行。下列命令都在仓库根目录执行。前两项无需编译桌面应用。

| 改动 | 快速检查 |
| --- | --- |
| Linux PDF 像素读取 | `sh tools/quick-pdf` 使用随仓库的小样本。也可指定 `sh tools/quick-pdf "/path/to/book.pdf" 9`。只读一页，不记录路径、原文或页图，退出后删除临时程序。 |
| 搜索、路径缓存与替换 | `sh tools/cargo-local test --locked --offline -p violet-workspace --lib --no-default-features review::` |
| 文本与撤销 | `sh tools/cargo-local test --locked --offline -p violet-core --lib` |
| 桌面接线或跨 crate 接口 | `sh tools/cargo-local check --locked --offline -p violet-app --bin violet` 只做类型检查。 |
| 语法压缩 | 按需运行 `python3 -B tools/test-tables.py`，需要核对增量解析、错误恢复和回退时再运行 `python3 -B tools/test-parsers.py`。沿用项目离线 Cargo 缓存时，先设置 `CARGO_HOME` 指向它。 |

[2026-12-31 的局部测量](measurements/2026-12-31-quick-io.json)使用独立进程、合成编辑输入和匿名本地 PDF 样本。单次测量只用于定位问题。编辑和检索记录分配器请求的堆字节，PDF 记录渲染后端完成时间，均不代表整个窗口的常驻内存或用户看到页面的时刻。

- **短编辑。** [撤销记录](../crates/violet-core/src/history.rs)在单次改动前后都不超过 24 字节时保存局部 UTF-8 字节。一次输入仍对应一次撤销。恢复时需回写少量文本，连续撤销的单步耗时会高于切换快照。多处改动和大段文本继续使用共享快照。
- **工作区检索。** [本地读取](../crates/violet-workspace/src/review/scan.rs)按 64 KiB 分块，跨块的行最多保留 4 MiB。完整校验 UTF-8、文件长度和摘要之后，才发布这份文件的正文命中。文件名仍可先显示。过晚出现的无效字节会使暂存匹配失效，这种输入可能比整份预检多做一次匹配。
- **语法表。** [构建脚本](../tools/grammar_tables.py)保留原有稠密表分块，额外让稀疏状态共享有序的符号列表。只有一个符号时直接内联。九套语法的稀疏数据与索引合计从 1,978,762 字节降至 937,788 字节。该差值不包括查表代码、链接对齐和下载压缩。
- **PDF。** 通过 `pdfinfo` 和 `pdftoppm` 并行请求页数与上次阅读的页面。底图和高清局部使用同一坐标系，保持与文字层和已有批注对齐。旋转检查 `rotated_tiles_match_the_visible_page` 使用四种方向的合成页面。单页快速检查只计 Poppler 与像素转换。

### PDF 和常驻文件夹的桌面检查

[Linux 试用版短测](measurements/2026-12-31-linux-try.json)记录了外部窗口采样、目录活动和适用边界。使用隔离的应用状态目录。真实书页和文件路径不进入报告。

工作区参考了 [IntelliJ IDEA 在搜索时排除卸载模块的做法](https://www.jetbrains.com/help/idea/unloading-modules.html)和 [VS Code 对目录监听的排除策略](https://code.visualstudio.com/docs/setup/linux)。Strelitzia 默认只监听已展开的目录、已打开文件所在目录和相关 Git 元数据。手动暂停另外收窄主动检索范围。Git 的[后台刷新说明](https://git-scm.com/docs/git-status)解释了扫描未跟踪文件和可选索引写入的成本。应用保留未跟踪文件，复用已知仓库状态，继续传递 `--no-optional-locks`。

1. 指定一本大 PDF 打开，检查窗口首个可见书页。切到连续滚动，页码跳转后放大三次，停在两页之间切换标签，返回后核对同一位置。确认单页模式仍能使用方向键。检查[回切缓存](../crates/violet-app/src/tex/recent.rs)与[跨页几何](../crates/violet-app/src/tex/flow.rs)。
2. 打开两个本地目录，分别收起和暂停第一个。搜索同一个只在第一个目录内出现的名称和正文，检查暂停时不命中、手动恢复后重新命中。进入已知仓库内的普通子目录不应额外触发 Git 状态扫描。
3. 在临时文件中输入后暂停目录，撤销并保存，核对原始字节。启用恢复会话后复查无参数重启。离线目录不应被自动探测。两个可用标签之间的锁定占位标签不应阻挡正反向切换。检查[暂停策略](../crates/violet-app/src/jobs/pause.rs)和[会话恢复](../crates/violet-app/src/session.rs)。

## 后台工作与性能基准

前台 I/O 与后台解析各有一个有界队列，当前容量各为 64。每个队列按需启动至多两个工作线程。一次输入会让后台任务在开始前至多等 12 ms，每项任务只等一次。提交通道已满时，调用方要处理提交失败并释放对应的等待状态。后台结果还需校验版本。解析结果和视口内容允许失效，回收时需保留用户的文本与撤销历史。

文件系统监听使用[待处理路径集合](../crates/violet-app/src/jobs/watch.rs)保存通知。后台回调先登记路径，再尝试唤醒窗口。结果通道满时，下一次处理其他结果也会检查是否需要启动计时。80 ms 内的新变更加入同一批，超过 512 个不同路径时请求重新扫描。F5 走同一入口。监听路径包括用户主动打开的 `.tmp` 前缀文件。

文件内容变化仍要检查冲突和 Git 状态。只有目录列表或加载状态发生可见变化时才需要更新文件栏。为避免长目录逐项比较拖慢前台，最多比较 2,048 项，超出时直接更新列表。可用 `VIOLET_BINARY="$PWD/dist/violet" sh tools/smoke watch` 复核文件栏增删、外部重载、冲突和突发变动。

更新平台补丁后，先在独立目标目录运行[构建和验证](storage.md)，再分别检查两版程序与各模块。更改训练输入、链接布局或依赖路径时，旧排序记录可能失效。保留原记录，给新程序建立对应的训练清单。发布摘要、调试符号和实测数据须指向同一组输入。

首绘回调、可编辑确认、合成器呈现和屏幕文字探针各有独立的观测点。[性能报告](performance.md)说明了计时边界、输入采样与冷副本条件。以可执行文件的摘要区分构建，单独记录额外日志、CPU 调度限制和后台构建负载。不要把带诊断开销的结果混入验收。

## 较长实现的复核记录

| 位置 | 保留在同一处的原因 | 修改时的检查点 |
| --- | --- | --- |
| [主窗口](../crates/violet-app/src/main.rs)、[输入适配](../crates/violet-app/src/input.rs) | 前者集中声明窗口与文档的共同状态，后者实现完整的平台输入约定。文件读写、命令和恢复已各有模块。 | 新状态应先判断归属文档、窗格或窗口。平台 UTF-16 与缓冲区 UTF-8 位置需能往返。 |
| [行内对象](../crates/violet-editor/src/viewport/inline.rs)、[视口绘制](../crates/violet-editor/src/viewport.rs) | 排版、折行和命中测试共享同一组几何数据。`paint` 在一次绘制中顺序产生裁剪、行位置和悬浮对象。 | 不能在绘制与命中路径各算一份偏移。改动后检查四档缩放及折行后的选区。 |
| [Markdown 解析](../crates/violet-document/src/lib.rs) | `markdown` 按事件顺序维护块与行内状态，交错的进入、退出事件依赖同一栈。 | 检查嵌套列表、表格、链接和代码块结束后的状态恢复。 |
| [文案](../crates/violet-app/src/language.rs)、[命令](../crates/violet-app/src/commands.rs)、[任务回送](../crates/violet-app/src/jobs.rs) | 三个位置各自按语言、命令或事件平铺分派。耗时操作已有独立实现。 | 增加分支时覆盖禁用、队列满和过期结果路径，保留键盘入口。 |
| [窗口](../crates/violet-app/src/ui.rs)、[覆盖层](../crates/violet-app/src/ui/overlay.rs)、[侧栏](../crates/violet-app/src/ui/sidebar.rs)、[替换面板](../crates/violet-app/src/ui/review_panel.rs)、[窗格](../crates/violet-app/src/ui/pane.rs) | 每个函数组装一棵 GPUI 视图。业务逻辑与数据准备已经从视图中分离。 | 更新视图时检查焦点、滚动位置和虚拟列表复用。避免在绘制时遍历整个工作区。 |
| [热路径样例](../crates/violet-app/examples/hot_paths.rs)、[汇总](../benchmarks/scorecard.py) | 单独的基准驱动和同一轮测量的统计过程需要统一设置与样本顺序。 | 新负载需保存原始慢样本并单独测试过滤和分位数规则。 |
