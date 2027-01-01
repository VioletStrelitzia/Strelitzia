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

## Markdown 双引擎

日常改动用 `python3 -B tools/dev.py quick markdown` 或 `python3 -B tools/dev.py check markdown`。以下实验分开运行。优化版需要已准备好的离线依赖和构建缓存，首次构建时间单列。

| 命令 | 输入和终点 |
|---|---|
| `python3 -B tools/dev.py md-diff` | 锁定的 1,018 条上游输入、项目夹具、仓库文档、16 组各 32 步的编辑历史 |
| `python3 -B tools/dev.py md-diff --ci --optimized` | 两个隔离的优化探针，128 组各 128 步。CI 使用相同规模和开发配置 |
| `python3 -B tools/dev.py md-replay` | 七种局部编辑与 2,048 段冷页回放。检查解析量与全量重算 |
| `python3 -B tools/dev.py md-large` | 生成八种精确字节数的 Rope。单列首区、全局、跳转、换行、跨阈值和撤销 |
| `python3 -B tools/dev.py md-profile` | 无窗口、两个优化探针、两轮交替，分别量连续字符串、Rope 事件、文档构建和析构。包含堆计量，默认不启动应用 |
| `python3 -B tools/dev.py md-report --measure` | 优化探针，先交替两对，有较大差异再增加到四对或六对。可用 `--cpu 2` 指定 Linux 逻辑核 |
| `python3 -B tools/dev.py md-report --desktop` | 对照已构建的两份 Linux Full 程序。使用私有 Xvfb、软件 Vulkan、xdotool、xclip、Pillow 与 ImageMagick 的 `import` |
| `python3 -B tools/dev.py md-report --archived` | 只读已审核的数据，复算摘要并生成离线报告 |

`md-profile` 给热缓存检查留 120 秒。结果单独写入 `target/lab/markdown/profile/results.json`。Linux 可以追加 `--cpu 2` 绑定可用的逻辑核。每个程序每轮每个指标先预热一次，保留六次原始记录。`pairs` 的时钟包含析构，`phases` 则在同批诊断中用两个间隔分别记录构建与析构。两组独立实验只用来帮助归因，不宜直接相减。需要采样分析时，可直接运行该目录下的 `markdown_cost-native --stages mixed document 32`，只重复混排文档构建。可用场景为 `mixed`、`prose`、`table`，计量段为 `flat`、`rope`、`document`。

本机仍有首版试验的两个 `markdown_cost-*` 探针时，`python3 -B tools/dev.py md-profile --cpu 2 --pairs 4 --with-archived` 会从 `target/lab/markdown` 核对[首版摘要](../measurements/2027-01-01-markdown-engine.json)，再按四个不同的执行位置复测。文件缺失或不匹配会终止，不会从网络下载。新签出直接运行 `md-profile` 就能复测两个当前引擎。[四程序实测](../measurements/2027-01-01-markdown-profile.json)保留了原始顺序和慢样本。

在同一提交依次完成[试用构建](distribution.md#双引擎试用)、`md-diff --ci --optimized`、`md-large` 和 `md-report --measure`，再执行 `python3 -B tools/dev.py md-report` 汇总。可选的桌面数据有对应的程序摘要。结果目录为 `dist/0.3-dev/markdown-engine`，平台子目录存在时会重新校验所有文件。既有文件来自另一提交时，应保留在原有独立目录，不要混合数据。

本机私有语料需要显式指定 `STRELITZIA_VAULT`，不参加 CI。旧对照报告仅在传入 `--include-local-counts` 时纳入普通抽样的匿名计数。公开记录仍需人工检查并登记摘要。

取消实验按三个时点请求停止，记录预计停止点到第一次检查以及返回的时间。桌面实验分别按两种顺序启动，每个程序每轮 64 个输入和 64 个滚动，合计每类 128 个事件。十标签检查单独记录回访的视口绘制和 PSS。细节见[差分说明](../research/markdown-validation.md)。

## 真实笔记副本

仅在本机设置 `STRELITZIA_VAULT`，值为笔记库的绝对路径。也可在忽略的 `target/local.toml` 中填写 `markdown_vault`。工具不会从历史会话寻找真实目录。所有命令均拒绝在 GitHub Actions 读取私人样本。

~~~sh
python3 -B tools/dev.py md-diff --local-vault --boundaries
python3 -B tools/dev.py md-profile --local-vault --cpu 2 --pairs 4
python3 -B tools/dev.py md-vault --current "$NATIVE" --baseline "$REFERENCE"
python3 -B tools/dev.py md-vault --current "$NATIVE" --baseline "$REFERENCE" --fixed-intervals
~~~

- `md-diff --local-vault` 默认按大小分层。加 `--boundaries` 后使用优化探针，先选 32 份较长文本，余下按相对路径摘要排序，总计最多 64 份及 32 MiB。只用元数据排序，排除隐藏目录、符号链接与超限文件。输入和删除的每一步都会对照完整重算，最后的逆操作必须回到初始投影。检查额外编辑点时仅选取不超过 128 KiB 的样本，每个类别至多两份。结果仅保留计数、程序集摘要和匿名差异位置。
- `md-profile --local-vault` 使用相同选样，默认两轮，计时之外准备输入。`--cpu` 仅用于 Linux，数字要在本机允许的逻辑核范围内。探针从标准输入逐份接收字节，只输出批次汇总。它不读取目录。单个文件上限 20 MiB。私有语料不能和旧的合成计时程序混用。
- `md-vault` 是显式的 Linux 窗口检查。设置 `NATIVE`、`REFERENCE` 为可信的本机程序路径。省略 `--baseline` 只检查当前程序。工具需要可独立编辑、有空引用行隔开的短段落，以及十份内容不同、没有图片嵌入的笔记。找不到相应场景时终止并说明原因。每次在独立的临时工作区和 Xvfb 里打开新副本，检查按键、保存、撤销、滚动和标签身份。普通模式会改变输入节拍，并在支持记录标签命令的版本上再连续切换三圈。`--fixed-intervals` 用于复核固定节拍下的等待。
- 结束时逐份重读原件并核对 SHA-256。结果保存在 `target/lab/markdown`，出错时也不要把本机目录或原始日志附到公开问题中。可复现的语法错误应另写合成反例。详见[默认引擎评估](../research/markdown-validation.md#一次回车如何改变默认选择)。
