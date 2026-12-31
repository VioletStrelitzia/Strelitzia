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
