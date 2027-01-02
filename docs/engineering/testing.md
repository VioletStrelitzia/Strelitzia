# 测试口径与故障定位

| 改动 | 低成本合约 | 桌面复核 |
|---|---|---|
| 文字与撤销 | `cargo test --locked -p violet-core --lib` | 输入后保存，一次撤销，全文字节相同 |
| 阅读器 | `cargo test --locked -p violet-reader --lib` | Ctrl+Alt+Q、下一页、放大、引用到笔记 |
| 导航与布局 | `cargo test --locked -p violet-workbench --lib` | 同库相对路径、跨库别名、两个窗格 |
| 文件和搜索 | `cargo test --locked -p violet-workspace --lib --no-default-features review::` | 名称和正文、暂停目录、失效快照 |
| 排版与图像 | `cargo test --locked -p violet-editor --lib` | 中文、数学、双向文字、Emoji、缩放 |
| 轨迹 | `cargo test --locked -p violet-document --lib trajectory` | 首屏、字段编辑、取消、回退 |
| 方法变化 | `python3 -B tools/dev.py replay --history` | 重放只用于核对统计规则 |

## 批注、笔记、迁移与回跳

~~~sh
python3 -B tools/dev.py reading-flow
~~~

[完整操作](../../tools/lab/reading_flow.py)在独立虚拟桌面中使用仓库随附的 PDF、EPUB 和新建的中文笔记。它通过 Ctrl+P 和 Alt+Enter 打开对侧笔记，拖选示例标题，写入评论，引用到光标处。检查撤销、重做和手动保存的字节，再关窗移动临时书库，重新绑定别名，重开笔记回到原文。最后从 EPUB 第三章新建草稿并回跳。两本书都必须逐字节不变。

这条操作使用 1280 × 840、比例 1 的中文窗口。约定的点击位置只在测试驱动中。改变工具栏、字号或示例标题时需要人工核对位置。默认的 `check reader` 只做较短的翻页、缩放和引用检查。两者都不需要真实书库。已有可信构建时可加 `--binary "$APP"` 跳过编译，输出记录在 `target/lab/reading-flow.json`。

## 失败也是输出

先把可复现问题缩到一个小输入，优先合成夹具。对解析器比较增量结果和全量结果，对视图检查显示与命中使用同一几何，对文件检查提交前后的原始字节。队列满、取消、关窗、文档重载和过期返回都属于合约。

[Windows 图形检查](../../crates/violet-app/tests/reader_windows.rs)和[Linux Vulkan 检查](../../crates/violet-app/tests/indirect.rs)需要显式选择。源码中的忽略项不会因为常规测试通过而自动升级为已验证。

## 短对照的终点

配对使用相同的合成样本。阅读器等到窗口绘制和示例 PDF 页图都就绪，表格和轨迹等到各自的视口记录，编辑等到可编辑事件，空窗只等窗口绘制。查询从注入文字开始，到看到 12 个预期结果。观察器每 12 ms 轮询一次记录，差异包含采样和进程启动抖动。这些数字不能充当外部像素时间。

Linux 每个阶段还记录子进程 CPU 秒、输入和输出块计数，以及截至该阶段观察到的最大子进程 RSS。进程累计最大值不能相加。不同阶段的结果及所用程序身份保存在 `target/lab/last.json`。

## 正式研究与开发观察

常规、程序冷副本、全新缓存、实际画面、长时间驻留分别报告。保留原始慢样本。按键事件与视口回调可以重叠，禁止相加。正式对照显式绑定两个不同的镜像，并确认版本、硬件、后端和采样条件。

~~~sh
python3 -B tools/dev.py benchmark --full --current "$CURRENT" --baseline "$BASELINE"
~~~

完整命令需要预先准备的 Linux 图形环境，包含 50 轮启动对照，耗时明显长于开发检查。持续编辑长测仍需单独选择。更详细的规则见[评估研究](../research/evaluation.md)。

<a id="markdown-双引擎"></a>
## Markdown 原生内核

日常改动用 `python3 -B tools/dev.py quick markdown` 或 `python3 -B tools/dev.py check markdown`。以下实验分开运行。优化版需要已准备好的离线依赖和构建缓存，首次构建时间单列。

| 命令 | 输入和终点 |
|---|---|
| `python3 -B tools/dev.py md-diff` | 锁定的 1,018 条上游输入、项目夹具、仓库文档、16 组各 32 步的编辑历史 |
| `python3 -B tools/dev.py md-diff --ci --optimized` | 单一优化探针与冻结摘要，128 组各 128 步。CI 使用相同规模和开发配置 |
| `python3 -B tools/dev.py md-replay` | 七种局部编辑与 2,048 段冷页回放。检查解析量与全量重算 |
| `python3 -B tools/dev.py md-large` | 生成八种精确字节数的 Rope。单列首区、全局、跳转、换行、跨阈值和撤销 |
| `python3 -B tools/dev.py md-profile` | 无窗口、同一探针两轮，分别量连续字符串、Rope 事件、文档构建和析构。包含堆计量，默认不启动应用 |
| `python3 -B tools/dev.py md-report --measure` | 原生内核计时和堆计量。可用 `--cpu 2` 指定 Linux 逻辑核 |
| `python3 -B tools/dev.py md-report --desktop` | 检查已构建的原生 Linux Full 程序。使用私有 Xvfb、软件 Vulkan、xdotool、xclip、Pillow 与 ImageMagick 的 `import` |
| `python3 -B tools/dev.py md-report --archived` | 只读已审核的数据，复算摘要并生成离线报告 |

`md-profile` 给热缓存检查留 120 秒。结果单独写入 `target/lab/markdown/profile/results.json`。Linux 可以追加 `--cpu 2` 绑定可用的逻辑核。每个程序每轮每个指标先预热一次，保留六次原始记录。`pairs` 的时钟包含析构，`phases` 则在同批诊断中用两个间隔分别记录构建与析构。两组独立实验只用来帮助归因，不宜直接相减。需要采样分析时，可直接运行该目录下的 `markdown_cost-native --stages mixed document 32`，只重复混排文档构建。可用场景为 `mixed`、`prose`、`table`，计量段为 `flat`、`rope`、`document`。

旧的四路对照只读取[已审核历史记录](../measurements/2027-01-01-markdown-engine.json)。当前程序不加载旧探针。首次准备上游测试数据可显式运行 `python3 -B tools/dev.py md-diff --fetch-inputs`。测试工具先核对压缩包 SHA-256，再读取指定测试文件中的输入串。

`md-report` 读取本地新测量。`md-report --archived` 将历史报告重建到 `target/lab/markdown/archive`。[原生试用构建](distribution.md#原生试用构建) 和 [窗口计时](../research/text-editing.md#六解析只用-01-ms为什么敲字还要等一帧) 单独执行。

本机私有语料需显式指定 `STRELITZIA_VAULT`，不参加 CI。只公开审查过的匿名汇总。

首轮实验按三个时点请求取消，分别记录请求到首次检查、请求到返回的时间。当前桌面检查对原生版启动两轮，每轮采集 64 次输入和 64 次滚动。十标签检查单独记录回访的视口绘制和 PSS。详见[差分说明](../research/markdown-validation.md#从活的第二套程序到冻结的逐例基线)。

## 真实笔记副本

仅在本机设置 `STRELITZIA_VAULT`，值为笔记库的绝对路径。也可在忽略的 `target/local.toml` 中填写 `markdown_vault`。工具不会从历史会话寻找真实目录。所有命令均拒绝在 GitHub Actions 读取私人样本。

~~~sh
python3 -B tools/dev.py md-diff --local-vault --boundaries
python3 -B tools/dev.py md-profile --local-vault --cpu 2 --pairs 4
python3 -B tools/dev.py md-vault --current "$NATIVE" --baseline "$BASELINE"
python3 -B tools/dev.py md-vault --current "$NATIVE" --baseline "$BASELINE" --fixed-intervals
~~~

- `md-diff --local-vault` 默认按大小分层。加 `--boundaries` 后使用优化探针，先选 32 份较长文本，余下按相对路径摘要排序，总计最多 64 份及 32 MiB。只用元数据排序，排除隐藏目录、符号链接与超限文件。输入和删除的每一步都会对照完整重算，最后的逆操作必须回到初始投影。检查额外编辑点时仅选取不超过 128 KiB 的样本，每个类别至多两份。结果仅保留计数、程序集摘要和匿名差异位置。
- `md-profile --local-vault` 使用相同选样，默认两轮，计时之外准备输入。`--cpu` 仅用于 Linux，数字要在本机允许的逻辑核范围内。探针从标准输入逐份接收字节，只输出批次汇总。它不读取目录。单个文件上限 20 MiB。私有语料不能和旧的合成计时程序混用。
- `md-vault` 是显式的 Linux 窗口检查。设置 `NATIVE`、`BASELINE`（优化前的自研版） 为可信的本机程序路径。省略 `--baseline` 只检查当前程序。工具需要可独立编辑、有空引用行隔开的短段落，以及十份内容不同、没有图片嵌入的笔记。找不到相应场景时终止并说明原因。每次在独立的临时工作区和 Xvfb 里打开新副本，检查按键、保存、撤销、滚动和标签身份。普通模式会改变输入节拍，并在支持记录标签命令的版本上再连续切换三圈。`--fixed-intervals` 用于复核固定节拍下的等待。
- 结束时逐份重读原件并核对 SHA-256。结果保存在 `target/lab/markdown`，出错时也不要把本机目录或原始日志附到公开问题中。可复现的语法错误应另写合成反例。详见[默认引擎评估](../research/markdown-validation.md#一次回车如何改变默认选择)。

<a id="frame-lab"></a>
## 隔离的帧延迟短测

[方法和观察](../research/text-editing.md#六解析只用-01-ms为什么敲字还要等一帧)使用 Linux 调优版。默认 CI 不启动个人输入法或真实桌面。像素工具需要独立 Xvfb、XTest、xdotool、Pillow，嵌套 Wayland 还要安装 Weston。工具只保留数字。每组先观察 12 次输入、12 次滚轮，再连续滚动 16 次并观察停止后的一秒。测量中 `VIOLET_INTERACTION_TRACE=1` 使同一程序可选择 `VIOLET_PACE=0` 对照原调度，文档语义和静默期算法保持相同。常规使用不启用帧时间戳。

~~~sh
BIN="$PWD/dist/0.3-dev/markdown-native/linux-x64/native/violet"
python3 -B tools/dev.py md-latency
python3 -B tools/dev.py md-latency --wayland
python3 -B tools/dev.py md-latency --wayland --reverse
python3 -B tools/dev.py md-latency --reverse
~~~

外部像素和合成器时间要在可见窗口中配对。被取代的场景、缺少反馈和收到 `discarded` 的提交不能借用下一帧的数据。若要在当前 Wayland 会话验证合成器，可单独编译内置合成输入的诊断程序。它会先后打开两个临时窗口，各运行约 4 秒。事件只投给程序自己的测试文档。请让窗口保持可见。正式机器码和普通试用版都不包含该入口。

~~~sh
CARGO_TARGET_DIR="$PWD/target/packed" CARGO_INCREMENTAL=0 VIOLET_PUBLISH=0 VIOLET_LINK_ONLY=1 VIOLET_MD_TRIAL=1 VIOLET_LATENCY_BUILD=1 sh tools/verify packed
python3 -B tools/lab/md_surface.py target/packed/release/violet --output target/lab/surface.json
~~~

本机有可信的 Fcitx5 万象方案、预编译词典、Lua 与 OpenCC 时，可选以下测试。启动时复制到临时配置，不读用户学习库，不改变当前会话。两组 XIM 模式用独立词频状态。第二候选按该词典的“中温”核对。不同词典需先核实候选顺序，不能直接把词序变化归因于编辑器。

~~~sh
python3 -B tools/lab/md_ime.py "$BIN" --rime "$HOME/.local/share/fcitx5/rime"
~~~

## 专用内核检查

普通 `quick markdown` 运行字素与按词移动、原生大小写折叠、Markdown 容器、投影和 512 次短编辑检查。开发者无需下载 Unicode 源数据。`text-kernel` 在已有依赖缓存的机器上采用 120 秒预算。它只准备合成数据和一个自动清理的临时工作簿。

~~~sh
python3 -B tools/dev.py quick markdown
python3 -B tools/dev.py text-kernel
python3 -B tools/dev.py text-kernel --extended
cargo test --locked -p violet-document --lib exhaust_calendar_against_previous_date_arithmetic -- --ignored
~~~

1. 两轮各四次热观察，堆计量与计时分开。`motion` 是遍历给定字符串的全部前进和后退动作，`layout_breaks` 只枚举可安全切分的字素起点。`document` 含释放。`xlsx` 复用打开的工作簿，每轮重新读取、投影和释放工作表。
2. Linux 可用 `--cpu 2` 绑定可用逻辑核。观察文件写入 `target/lab/markdown/text/results.json`，没有自动更新公开基线的功能。时间只能用于筛查。结果内容、输入量、分配和峰值另行验证。
3. `--extended` 使用[长语料](../../tools/lab/text_cases.py)，按换行长度、容器前缀和批次边界生成 480 例，再加 256 例带逆操作的混排、96 例转义表格和 168 例定义延续。1,000 个输入和 512 次编辑的分组签名来自 `ca57627` 旧原生程序。每一步仍核对 Rope 和连续输入以及增量与完整文档。改动期望值须单独审阅。
4. 维护者显式执行 `python3 -B tools/text_tables.py --fetch` 才会在缺文件时下载 Unicode 18 数据。校验后可离线执行 `python3 -B tools/text_tables.py` 逐字节验证。`--write` 仅供人工审查过的数据升级。

[短测原始记录](../measurements/2027-01-02-text-kernel.json) · [源码与数据来源](../../crates/violet-markdown-native/tables/README.md)

## 长段落、轨迹与中文检索

~~~sh
cargo test --locked -p violet-editor --lib viewport::
cargo test --locked -p violet-markdown-native --lib inline::
cargo run --locked --release -p violet-document --example markdown_cost -- --scopes
cargo run --locked --release -p violet-document --example markdown_cost -- --records
cargo run --locked --release -p violet-workspace --no-default-features --example review_cost
~~~

前两条比较位置、命中、排版及语义。后三条使用固定生成的内容，只输出匿名数字。测试分配的轮次与计时分离。宽对象的 64 个额外字段、连续 32 次编辑、16,384 条路径和各种特殊换行都可以从仓库现有源码重建。冷缓存机器不应为了反复修改一处文本而执行整组发行构建。

[原始读数](../measurements/2027-01-02-layout-search.json)以 Linux 调优配置采集。基准侧将对应的新增示例命令带回旧实现，调优参数见 [interactive.toml](../../tools/interactive.toml)。两侧固定到同一个逻辑核，每次预热一次后采集四个计时，按 AB、BA 顺序轮换两或四对。每次取中位数，然后比较各次中位数的中位数。正文和测试生成器不计入解析临时堆峰值。常规命令用于复查结果和数量级。请保持构建参数相同再作计时对照。

## 公式与阅读缓存

~~~sh
cargo test --locked -p violet-core --lib clock::
cargo test --locked -p violet-document --lib math::
cargo test --locked -p violet-reader --lib
cargo test --locked -p violet-app --bin violet tex::
cargo test --locked -p violet-app --bin violet tiles::
cargo run --locked --release -p violet-reader --example pixel_cost
cargo run --locked --release -p violet-document --example markdown_cost -- --formula
cargo run --locked --release -p violet-document --example markdown_cost -- --formula --reverse
~~~

最后两条轮换正反顺序。配方分别绘制坐标、分式与求和恒等式。程序先逐字节核对参照、直接绘制和布局复用三条路径。每次输出中的 `time_ns` 是一次完成四个字号的时间。`peak` 和 `allocations` 来自独立计数轮。锁定的 ratex-render 只参与开发对照。[短测](../measurements/2027-01-02-reader-raster.json)使用 Linux 调优设置，冷构建时间另计。

Linux 上安装 Poppler 后还可验证四个方向的文字像素、非零裁剪原点和同密度裁剪反例。最后一条使用 Xvfb 与随仓库提供的书籍，验证批注、引用、移动书库、搜索细化和回跳。脚本向运行中的程序查询配置目录，支持独立试用配置。

~~~sh
cargo test --locked -p violet-app --bin violet rotated_tiles -- --ignored
python3 -B benchmarks/pdf_pages.py --mask-overlap
python3 -B tools/dev.py reading-flow
~~~

`pixel_cost --stdin` 也能接收一张本机 P6 帧。只在显式的本机实验中使用，最大边长 2,048。禁止把私人图像、书名、绝对路径和按书逐项的原始结果写入公开清单。测量程序的输入输出、文件系统缓存、系统 PDF 后端、显示回调和外部可见像素属于不同的计量环节。

## 页面单通道显示

先按本页的主机依赖准备 Rust、Python 3.12、Git 和锁定包。在 Linux 准备 Xvfb、XTest、xdotool、Mesa Vulkan 和 Poppler，在 Windows 将 `GPUI_FXC_PATH` 指向原生 Windows SDK 的 fxc.exe。先用 `cargo fetch --locked` 填充本机缓存，后续命令离线运行。

~~~sh
python3 -B tools/test-page-profile.py
~~~

[配套构建](../../tools/page_profile.py)校验锁定包，组合 GPUI 图像类型、平台着色器与应用特性。普通 Cargo 构建保留 BGRA。使用外部 `GPUI_SHADERS_DIR` 时无法核对预编译程序的采样约定，同样保留 BGRA。调试配套构建时可在启动前设置 `VIOLET_PDF_BGRA=1`，单独对照四通道路径。

Linux 检查包括图集插入、同一资源复用和显式释放，以及两次应用窗口操作。手工改用 Intel 时可在独立 Xvfb 中对已构建的试用程序运行 [page_surfaces.py](../../tools/lab/page_surfaces.py)，加 `--intel --scale 1.25`。只有合成样本会读取桌面像素，探针拒绝普通桌面。Windows 用 WARP 执行与正式管线相同的两段 HLSL 并读回输出。两种检查都不能替代真机显存与设备恢复试验。详见[结果和负对照](../research/rendering.md#从灰度缓存到纹理)。

## 共享字体栈

Linux 离线检查只需要已缓存的锁定依赖。`test-font-profile.py` 展开两种发行配置的正常依赖，并检查一次故意更换摘要的候选会被拒绝。`test-page-profile.py` 在 Linux 上还会编译配套的调优依赖，核对图集、旋转页、真实窗口与图表。

~~~sh
python3 -B tools/test-font-profile.py
~~~

要复现[成品对照](../research/binary-size.md#文字只有一行为什么要带三套字体表读取器)，使用同一源码、同一编译器与目标目录。仅第一次设置 `VIOLET_SHARE_SHAPING=0`。以下显式实验需要两次链接，使用独立的试用配置。Xvfb 比较另需 Python Pillow、ImageMagick、xdotool 和 xclip。

~~~sh
export CARGO_TARGET_DIR="$PWD/target/packed" VIOLET_MD_TRIAL=1
export VIOLET_LINK_ONLY=1 VIOLET_PUBLISH=0 VIOLET_EDITION=full
pair=$(mktemp -d)
VIOLET_SHARE_SHAPING=0 sh tools/verify packed
cp "$CARGO_TARGET_DIR/release/violet" "$pair/control"
VIOLET_SHARE_SHAPING=1 sh tools/verify packed
trial="$CARGO_TARGET_DIR/release/violet"
python3 -B tools/lab/font_equivalence.py "$pair/control" "$trial"
xvfb-run -a -s '-screen 0 2660x1860x24 -nolisten tcp' python3 -B tools/lab/md_visual.py "$pair/control" "$trial"
xvfb-run -a -s '-screen 0 2660x1860x24 -nolisten tcp' python3 -B tools/lab/font_equivalence.py --desktop "$pair/control" "$trial"
~~~

窗口观察用 `md_latency.measure` 保持帧调度启用，每轮依次输入六次、滚动六次并验证保存内容。X11 软件 Vulkan 对照次序为 ABBA、BAAB，嵌套 Weston 与 Intel Vulkan 用 ABBA。额外的桌面观测留给显式实验。

## 图片预览与上传

~~~sh
cargo test --locked -p violet-editor --lib media::raster
python3 -B tools/test-page-profile.py
~~~

第一步检查常规依赖，第二步在锁定依赖的私有副本上应用 JPEG 与平台图集适配后运行。试用程序能用 `VIOLET_COPY_UPLOADS=1` 单独恢复 Linux WGPU 的复制队列。需要 Pillow 的桌面命令只读合成图。`trial` 指向调优程序，`control` 指向对照版。Intel 硬件不可用时去掉 `--intel`，单独标记软件渲染结果。

~~~sh
xvfb-run -a -s '-screen 0 1440x1000x24 -nolisten tcp' python3 -B tools/lab/image_previews.py "$control" "$trial" --intel
xvfb-run -a -s '-screen 0 1440x1000x24 -nolisten tcp' python3 -B tools/lab/image_previews.py "$trial" "$trial" --intel --uploads --warm
xvfb-run -a -s '-screen 0 1440x1000x24 -nolisten tcp' python3 -B tools/lab/page_surfaces.py "$trial" --uploads
~~~

去掉 `--warm` 会让每对使用一份独立的新缓存并交换顺序。按两组结果判断是否有预热干扰。[记录与反例](../research/rendering.md#一张照片要复制几次)区分应用持有量、进程驻留和驱动实际分配。

## 语法动作表验证

在 Linux 准备好锁定的 Cargo 包、C 编译器、Git 与 patch。下面两条命令分别验证所有格子与真实语法树。Linux CI 还会在编译调优配置后检查代码高亮与折叠。Windows 原生检查覆盖相同的语法生成器，并从最终配置定位 HLSL，避免依赖补丁目录的层数。

~~~sh
python3 -B tools/test-tables.py
python3 -B tools/test-parsers.py
~~~

[短测](../../tools/grammar-cost.py)需要可信的上版生成目录。以下示例只在临时目录提取已知版本的构建工具，使用本机已验证的包缓存。工作树保持原样。对照目录含要编译和执行的 C 源码，只使用自己核验的来源。

~~~sh
base=$(mktemp -d)
git archive 09d1f64 Cargo.lock tools | tar -xf - -C "$base"
previous=$(cd "$base" && python3 -B tools/gpui.py)
python3 -B tools/grammar-cost.py "$(dirname "$previous")" --languages cpp rust latex python c bash yaml json toml --pairs 4
~~~

两组都用 `-Os`。每个进程计时五次完整构建、16 次单字节替换及其逆操作、三轮稠密状态前瞻枚举，再进行 8 × 65,536 次确定性随机查表。保留各段纳秒总数、输入摘要和结果校验。正式记录固定在可用的一个逻辑核上，编译与打开窗口的时间不混入查询。[数据和约束](../research/binary-size.md#把语法动作和位置分开保存)中包含两个被否决的实现。
