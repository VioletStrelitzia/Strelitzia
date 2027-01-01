# 从一次按键到一个像素

[架构](../architecture.md) · [源文本](../../crates/violet-core/src/lib.rs) · [视口](../../crates/violet-editor/src/viewport.rs)

在一份空白笔记中插入三行引用。编辑结束时，光标应落在第三行末尾，屏幕顶部应留在第一行。若两者复用同一种偏移变换，就会出现一个古怪的现象。剪贴板里可以复制出全部内容，眼前却只剩空白。

## 一　同一个字节位置的两种语义

设在第 0 字节插入 88 个字节。光标跟随新内容移到 88，视口锚点留在 0。对原位置之前的修改，两者都按字节差值平移。这是锚点的左右亲和性。

[可运行用例](../../crates/violet-workbench/src/lib.rs)覆盖了插入位置恰好等于可见行首的情况。文档内编辑和新增 Markdown 引用共用 `viewport_anchor`。撤销时保留修改对应的选择和保存序列。

~~~sh
cargo test --locked -p violet-workbench insertion_at_view_start
cargo test --locked -p violet-core --lib
~~~

<a id="frame-reuse"></a>
## 二　一帧里到底做了什么

~~~mermaid
sequenceDiagram
    participant IME as Input / IME
    participant Text as Buffer
    participant View as Viewport
    participant Job as Parser
    participant GPU as GPUI
    IME->>View: 标记临时文本及选择
    IME->>Text: 确认一个编辑事务
    Text->>View: 变化区间和字节差
    Text->>Job: 快照与版本
    View->>GPU: 复用未改变的字形
    Job-->>View: 验证版本与取消标记
    View->>GPU: 仅更新需要替换的结果
~~~

平台输入接口使用 UTF-16，Rope 的事务使用 UTF-8 字节，屏幕命中依赖字形簇。汉字、组合符号、双向文字和 Emoji 的边界不能通过固定倍数换算。预编辑文字暂存在独立 Rope 中。组合期间到期的非必要解析释放计时状态，取消或提交后的正常渲染重新接管。

[Xi 的增量折行](https://xi-editor.io/docs/rope_science_05.html)和[最小失效](https://xi-editor.io/docs/rope_science_12.html)提出把文本的变化区间传到布局层。[GPUI 的跨帧布局](https://zed.dev/blog/this-month-in-gpui-2026-11)则保留了布局节点及未变化的文字测量。这里应先利用已有缓存。

如果连续几次改动都局限于各自的一行且行号不变，`Pending::dirty_rows` 列出这些行，未涉及的普通行保留投影。遇到跨行替换、模式切换、组合输入或解析版本变化时保守重算。跨行表格和公式需要额外检查整个分组。单样式长段落只在原文字节数、字形和边界上下文相同的情况下复用[稳定后缀](../../crates/violet-editor/src/viewport/inline/stable.rs)。任意复杂段落仍需完整断行。

## 三　让返回旧标签变得安全

同一段文字可以共享已排好的字形，但链接目标、偏移、选区和当前行必须重新绑定。两个文档都出现“导读”，其链接有可能指向完全不同的文件。

检查 [复用条件](../../crates/violet-editor/src/viewport/cache.rs) 与 [命中映射](../../crates/violet-editor/src/viewport/inline.rs)。使用 `cargo test --locked -p violet-editor --lib` 验证混排、公式、字形、重用和点击边界。输入工作量可由 `python3 -B tools/dev.py check edit` 返回的 `shaped` 观察。

## 四　必须区别的终点

按键送达、视口回调、GPU 提交、合成器反馈和实际像素变化有不同的起点和终点。时间区间有重叠。短测只给出窗口回调数据。需要用户可见延迟时，使用[屏幕观察器](../../benchmarks/visible.py)，并把显示后端、图形驱动和采样间隔一起记录。

<a id="markdown-cost"></a>
## 五　重写 Markdown 解析器能省多少

一个问号把两件事带到了一起。写下 `**示例：如何读图？**这行接着写` 时，严格遵循 [CommonMark 0.31.2](https://spec.commonmark.org/0.31.2/#right-flanking-delimiter-run) 的渲染器会保留星号。再在“示例”之间插入一个字，旧版 Strelitzia 还会重新分析整份笔记。前者来自分隔符规则，后者来自编辑器对可独立更新段落的选择。

### 把一次打开拆开

项目锁定的 [pulldown-cmark 0.13.6](https://docs.rs/crate/pulldown-cmark/0.13.6) 通过事件接口交付结果。构造 `Parser` 时已经执行第一遍块结构扫描，行内语法随后解析。应用再把事件转为文档行、标记、链接、折叠范围和代码高亮。解析器释放以后，后面这些内容仍要供滚动和点击使用。

在 Linux x86-64 上，用现有优化构建的库对照了修改前后的文档构建。每组 6 轮，表内为中位数。纯解析一列单独统计已有连续字符串上的所有事件，另外两列从已有 Rope 开始，包含解析、构建与结果释放。它们不含文件读取、排字和 GPU 呈现。不能直接把两次独立计时相减当作精确归因。

| 输入 | 解析器 / ms | 文档构建，改前 / ms | 文档构建，改后 / ms | 解析器峰值 / MiB |
|---|---:|---:|---:|---:|
| 中文手册，约 40 KiB | 0.167 | 0.494 | 0.435 | 0.14 |
| 性能文档，约 240 KiB | 0.893 | 6.477 | 6.051 | 0.74 |
| 中文纯段落，1 MiB | 1.080 | 4.400 | 2.723 | 1.51 |
| 标题、列表、链接和公式，约 100 KiB | 0.759 | 1.715 | 1.358 | 0.64 |
| 同类混排，1 MiB | 7.970 | 20.378 | 16.460 | 6.81 |
| 含链接的表格，256 KiB | 3.947 | 8.539 | 6.541 | 6.63 |

[输入摘要、原始计时与分配观测](../measurements/2027-01-01-markdown.json)分开记录了时间和内存。峰值是新增 Rust 堆分配的请求字节，包含向量的预留空间。1 MiB 混排样本在解析器存活时，三个独立进程的阶段 PSS 增量均约 6.23 MiB，释放后与起点相差 12 KiB。还要另看文档结果，改后保留约 4.93 MiB，构建过程总峰值约 12.67 MiB。输入文本、字形、图形资源和其他标签都另计。

### 两个小改动

[行号游标](../../crates/violet-document/src/source_lines.rs)从同一段连续文本向前查找相邻边界，直接调用 [Ropey 的换行算法](https://docs.rs/ropey/1.6.1/ropey/str_utils/index.html)。每次至多前进四行，每行至多取 1,024 字节。回退、远距离跳转和无法确认的边界交给 Rope。测试对照 CRLF、单独回车、Unicode 行分隔符、Emoji 和反向访问。

[中文加粗](../../crates/violet-document/src/cjk.rs)只处理解析器留在普通文本里的相邻星号。补认的结束标记要求中文标点在左、汉字在右，不能跨越换行或单元格。已有语法配对优先，链接、行内代码和公式保留自己的范围。所有标记仍指向原文。

[局部更新](../../crates/violet-document/src/incremental.rs)在解析前后使用同一个段首条件。两份 27,017 行的混排样本各向以双星号开头的独立段落插入一个汉字，一份使用问号紧贴汉字的写法，另一份把标点放到结束标记之后。修复前文档更新约 20.6–20.8 ms，修复后约 7 µs。前一个样本的额外分配峰值从 12.64 MiB 降到 19.32 KiB。每一行都与完整重算对照。跨段修改、引用定义等仍可能回退。计时从提供变更范围后开始，不含输入事件、等待合并、写入和绘制。

### 有哪些优化暂时不做

- **整库替换**　对照构建中可按符号名直接识别的解析器机器码约 136 KiB。独立小程序加入偏移事件遍历后增加约 238 KiB，包括表和依赖。两种测法都无法预言替换解析器后主程序会小多少。只有全量扫描或单个大块的等待占主导，才值得重启选型。
- **全局开启 SIMD**　同配置的小实验里混排从 8.12 到 7.87 ms，表格从 3.98 到 4.30 ms。样本少，方向不一致。
- **缩小树索引**　用检查过范围的 32 位索引替代本机字长，混排峰值从 6.81 到 5.81 MiB。只做了局部事件核对，未引入长期维护的解析器分支。
- **固定分块**　按已知安全边界切开合成文档，120,344 个事件与偏移逐一相同，解析器峰值降到约 0.21 MiB。换成跨块引用、围栏、列表或脚注便会得到错误结果。后续研究必须保留跨段语义。

### 复查方法

后续的 [0.3 文档内核研究](../README.md#文档内核)已经完成独立原型。这里保留的是采用两个引擎之前的决定与观测。正式默认路径目前仍用参考引擎。

[独立示例](../../crates/violet-document/examples/markdown_cost.rs)提供当前版本的合成输入、单行修改、计时与堆计量。第一次 release 构建需要准备依赖，不纳入日常检查。运行示例不会启动桌面或读取私人笔记。

~~~sh
cargo run --locked --release -p violet-document --example markdown_cost
cargo run --locked --release -p violet-document --example markdown_cost -- --heap
cargo test --locked -p violet-document --lib bold_initial_paragraphs
~~~

普通示例和打包配置的编译参数不同。跨版本比较要固定输入和编译配置，按交替顺序重新测量。需要复查交互时，可用[两个独立代码块](../brand/markdown-block-scroll.png)核对横向滚动、光标和命中位置。
