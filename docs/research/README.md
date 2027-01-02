# 研究地图 · Research atlas

[技术手册](../README.md) · [架构](../architecture.md) · [离线仪表板](../performance/dashboard.html) · [双引擎对照](../performance/markdown-engine.html) · [English](../engineering/english.md)

按问题维护专题。证据等级只说明验证走到了哪一步。每个结论的适用条件和复查理由见下方记录。

**E0** 外部思路  ·  **E1** 原理与适用性  ·  **E2** 独立实验  ·  **E3** 桌面操作  ·  **E4** 发行验收

| 问题 | 证据 | 决定 | 最小复查 |
|---|---|---|---|
| [无损灰度底图](document-reading.md#保留颜色的判据) | E3 | 采用 | `python3 -B tools/dev.py check reader` |
| [首屏双页合批](rendering.md#两条时间线) | E2 | 否决 | `python3 -B benchmarks/pdf_pages.py` |
| [视口分辨率与渲染取消](rendering.md#在读者前面留多大一块) | E3 | 部分采用 | `python3 -B tools/dev.py check reader` |
| [中文文字层与位置回映](document-reading.md#二从连续汉字回到原文) | E3 | 采用 | `python3 -B tools/dev.py check reader` |
| [把书页带进另一台电脑上的笔记](document-reading.md#批注如何跟着笔记迁移) | E3 | 采用 | `python3 -B tools/dev.py reading-flow` |
| [PDFium 渐进式渲染接口](document-reading.md#三边缘的-872-个差异) | E2 | 试验 | `cargo run --locked -p violet-reader --example pdfium_probe -- <LIBPDFIUM>` |
| [R8 单通道纹理](rendering.md#从灰度缓存到纹理) | E3 | 部分采用 | `python3 -B tools/test-page-profile.py` |
| [Windows 直接图形表面](rendering.md#windows-上少一次往返) | E2 | 试验 | `cargo test --locked -p violet-app --test reader_windows -- --ignored --nocapture` |
| [跨帧布局与输入](text-editing.md#二一帧里到底做了什么) | E2 | 部分采用 | `python3 -B tools/dev.py check edit` |
| [扫描与回访的缓存淘汰策略](caching.md) | E2 | 试验 | `python3 -B tools/dev.py replay` |
| [文件名、正文与目录清单](search.md) | E2 | 采用 | `python3 -B tools/dev.py check search` |
| [超长轨迹分段与偏移合并](search.md#轨迹为什么需要两种分段) | E2 | 采用 | `python3 -B tools/dev.py check trace` |
| [语法表和启动页布局](binary-size.md) | E3 | 部分采用 | `python3 -B tools/dev.py doctor` |
| [有限时间内的性能判定](evaluation.md) | E2 | 采用 | `python3 -B tools/dev.py replay --history` |
| [Markdown 解析器和文档更新各花多少](text-editing.md#五重写-markdown-解析器能省多少) | E2 | 部分采用 | `cargo run --locked --release -p violet-document --example markdown_cost -- --heap` |
| [一次按键为什么会让一整份文档重新解析](markdown-edits.md#一次按键为什么会让一整份文档重新解析) | E3 | 采用 | `python3 -B tools/dev.py quick markdown` |
| [编辑了两千个段落，内存为什么涨了五倍](markdown-memory.md#编辑了两千个段落内存为什么涨了五倍) | E2 | 采用 | `python3 -B tools/dev.py md-replay` |
| [如何让 Markdown 从任意位置恢复解析](markdown-resume.md#如何让-markdown-从任意位置恢复解析) | E3 | 试验 | `python3 -B tools/dev.py md-large` |
| [从 6,251 行解析器到 Strelitzia 自研内核](markdown-engine.md#从-6251-行解析器到-strelitzia-自研内核) | E3 | 试验 | `python3 -B tools/dev.py md-report --archived` |
| [为什么纯解析相近，完整构建却更慢](markdown-engine.md#为什么纯解析相近完整构建却更慢) | E3 | 采用 | `python3 -B tools/dev.py md-profile` |
| [两套 Markdown 引擎如何证明行为一致](markdown-validation.md#两套-markdown-引擎如何证明行为一致) | E3 | 采用 | `python3 -B tools/dev.py md-diff --ci --optimized` |
| [一次回车如何改变默认选择](markdown-validation.md#一次回车如何改变默认选择) | E3 | 已替代 | `python3 -B tools/dev.py quick markdown` |
| [冻结历史语义，保留单一原生内核](markdown-validation.md#从活的第二套程序到冻结的逐例基线) | E3 | 采用 | `python3 -B tools/dev.py md-diff --ci --optimized` |
| [解析、绘制、提交和外部像素](text-editing.md#六解析只用-01-ms为什么敲字还要等一帧) | E3 | 采用 | `python3 -B tools/dev.py md-latency` |
| [两千行只有一个段落时，解析器在等什么](markdown-engine.md#两千行只有一个段落时解析器在等什么) | E3 | 采用 | `python3 -B tools/dev.py text-kernel --extended` |
| [一份定义，几千次引用](markdown-engine.md#一份定义几千次引用) | E2 | 采用 | `python3 -B tools/dev.py quick markdown` |
| [一次退格应该删掉几个字节](text-editing.md#七一次退格应该删掉几个字节) | E3 | 采用 | `python3 -B tools/dev.py text-kernel --extended` |
| [收拢被反复编译的循环](binary-size.md#收拢被反复编译的循环) | E3 | 采用 | `cargo test --locked -p violet-workspace --lib shared_runtime_preserves_borrowed_results_timeout_and_cancellation` |
| [一列日期需要一个完整的历法库吗](binary-size.md#一列日期需要一个完整的历法库吗) | E2 | 采用 | `cargo test --locked -p violet-document --lib exhaust_calendar_against_previous_date_arithmetic -- --ignored` |
| [后台结果回来，是否需要排整屏](text-editing.md#八后台结果回来是否需要排整屏) | E3 | 采用 | `cargo test --locked -p violet-editor --lib viewport::` |
| [一个迟迟不闭合的左括号](markdown-engine.md#一个迟迟不闭合的左括号) | E2 | 部分采用 | `cargo run --locked --release -p violet-document --example markdown_cost -- --scopes` |
| [连续改一个字段会搬动多少事件](search.md#连续改一个字段会搬动多少事件) | E2 | 采用 | `cargo run --locked --release -p violet-document --example markdown_cost -- --records` |
| [搜索「统学」为什么还能找到「统计学」](search.md#搜索统学为什么还能找到统计学) | E2 | 采用 | `cargo run --locked --release -p violet-workspace --no-default-features --example review_cost` |
| [从排版指令到公式像素](rendering.md#从排版指令到公式像素) | E3 | 采用 | `cargo run --locked --release -p violet-document --example markdown_cost -- --formula` |
| [让常用公式躲过一次顺序扫描](caching.md#让常用公式躲过一次顺序扫描) | E3 | 采用 | `cargo test --locked -p violet-core --lib clock::` |
| [书页上大部分地方没有墨](document-reading.md#四书页上大部分地方没有墨) | E3 | 采用 | `cargo run --locked --release -p violet-reader --example pixel_cost` |
| [旋转过的纸和已经旋转过的字](document-reading.md#五旋转过的纸和已经旋转过的字) | E2 | 采用 | `cargo test --locked -p violet-app --bin violet rotated_tiles -- --ignored` |
| [搜索词增长以后，还有哪些页必须再读](document-reading.md#六搜索词增长以后还有哪些页必须再读) | E3 | 采用 | `python3 -B tools/dev.py reading-flow` |
| [两块重叠裁剪的采样反例](rendering.md#只补一条新露出的区域为什么有时拼不回来) | E2 | 否决 | `python3 -B benchmarks/pdf_pages.py --mask-overlap` |
| [末行才闭合，何时能交付第一个标记](markdown-engine.md#末行才闭合何时能交付第一个标记) | E2 | 采用 | `cargo run --locked --release -p violet-document --example markdown_cost -- --scopes --delivery` |
| [让正文和图表共享字体栈](binary-size.md#文字只有一行为什么要带三套字体表读取器) | E3 | 部分采用 | `python3 -B tools/test-font-profile.py` |
| [图片从解码器走到上传队列](rendering.md#一张照片要复制几次) | E3 | 部分采用 | `cargo test --locked -p violet-editor --lib media::raster` |
| [相同的类型为什么仍有两份代码](binary-size.md#相同的类型为什么仍有两份代码) | E3 | 采用 | `python3 -B tools/test-page-profile.py` |
| [把语法动作和位置分开保存](binary-size.md#把语法动作和位置分开保存) | E3 | 采用 | `python3 -B tools/test-tables.py` |

## 从结论追到代码

### 无损灰度底图

验证所有通道。只在缓存不可见页面时用一字节保存亮度。 复查条件为上传转换开始占据回切帧，或出现颜色与透明度差异。

[实现 · cool](../../crates/violet-app/src/tex/surface.rs) · [验证 · every_gray_level_round_trips_and_a_late_tint_survives](../../crates/violet-reader/src/pixels.rs) · [记录 · gray](../measurements/2026-12-31-reading-research.json) · [来源 1](https://blog.mozilla.org/nnethercote/2014/02/07/a-slimmer-and-faster-pdf-js/)

### 首屏双页合批

相邻两页合计更快，首张完整页面却更晚。首屏继续独立请求。 复查条件为输出能逐页交付，且后台预读不会推迟前台请求。

[实现 · open_at](../../crates/violet-app/src/tex/engine.rs) · [验证 · pair_test](../../benchmarks/pdf_pages.py) · [记录 · batch](../measurements/2026-12-31-reading-research.json) · [来源 1](https://manpages.debian.org/unstable/poppler-utils/pdftoppm.1.en.html)

### 视口分辨率与渲染取消

按视口安排预读，滚动时保留重叠图块。统一降低底图分辨率的方案已放弃。 复查条件为快速换向后出现空白帧，或静止后高清图块延迟超出原记录。

[实现 · Motion](../../crates/violet-reader/src/viewport.rs) · [验证 · cancels_a_renderer_that_has_not_written_the_header](../../crates/violet-app/src/tex/engine/stream.rs) · [记录 · linux_dev](../measurements/2026-12-31-reading-research.json) · [来源 1](https://github.com/mozilla/pdf.js/blob/master/web/pdf_rendering_queue.js) · [来源 2](https://github.com/mozilla/pdf.js/blob/master/web/pdf_page_detail_view.js) · [来源 3](https://www.nutrient.io/blog/rendering-pdfs-on-android/)

### 中文文字层与位置回映

按同行与横向距离拼接相邻汉字。搜索结果保留原文字框索引。 复查条件为遇到竖排、复杂分栏或组合字符的可复现反例。

[实现 · SearchText](../../crates/violet-reader/src/text.rs) · [验证 · same_line_chinese_keeps_original_boxes_and_column_barriers](../../crates/violet-reader/src/text.rs) · [记录 · word_gaps](../measurements/2026-12-31-iteration.json) · [来源 1](https://github.com/mozilla/pdf.js/blob/master/web/pdf_find_controller.js) · [来源 2](https://www.unicode.org/reports/tr29/)

### 把书页带进另一台电脑上的笔记

同库保留相对路径，跨库使用本机别名。移动合成书库并重开笔记后，链接仍能回到原页。 复查条件为书籍格式或批注身份发生变化，或同库移动笔记使相对路径失效。

[实现 · resolve](../../crates/violet-workbench/src/citation.rs) · [验证 · portable_cross_root_and_nested_relative_links](../../crates/violet-workbench/src/citation.rs) · [记录 · reading_flow](../measurements/2026-12-31-iteration.json) · [来源 1](https://spec.commonmark.org/0.31.2/#links) · [来源 2](https://www.rfc-editor.org/rfc/rfc3986#section-4.2)

### PDFium 渐进式渲染接口

单进程串行探针已验证调用边界。样例裁剪需要额外边缘，尚未交付原生模块。 复查条件为已验证页型的实际端到端性能有显著优势，并通过许可、校验与像素检查。

[实现 · PdfProviderV1](../../crates/violet-reader/src/provider.rs) · [验证 · render](../../crates/violet-reader/examples/pdfium_probe.rs) · [记录 · crop](../measurements/2026-12-31-reading-research.json) · [来源 1](https://pdfium.googlesource.com/pdfium/+/refs/heads/main/public/fpdf_progressive.h) · [来源 2](https://pdfium.googlesource.com/pdfium/+/refs/heads/main/public/fpdfview.h)

### R8 单通道纹理

配套着色器可以直接采样不透明灰度页。合成首页从 4,377,600 B 降到 1,094,400 B，四组 Linux 窗口对照共 20 个裁剪的 RGB 相同。 复查条件为更换图集、着色器编译器或颜色空间时复查。Windows 真机驻留和设备恢复单列。

[实现 · decode_surface](../../crates/violet-reader/src/pixels.rs) · [验证 · gray8_device_path_preserves_samples_and_rejects_a_single_tint](../../crates/violet-reader/src/pixels.rs) · [记录 · view](../measurements/2027-01-02-page-surface.json) · [来源 1](https://docs.rs/crate/gpui/0.3.0/source/src/platform.rs) · [来源 2](https://docs.rs/wgpu/latest/wgpu/enum.TextureFormat.html)

### Windows 直接图形表面

D3D11 WARP 已读回灰度纹理和系统 PDF 直接绘制的示例页。默认路径继续使用系统编码流。 复查条件为对照 Windows 真机的显存、渲染、设备丢失与批注位置。

[实现 · raster](../../crates/violet-app/src/tex/windows_pdf.rs) · [验证 · first_page_on_a_dxgi_surface](../../crates/violet-app/tests/reader_windows.rs) · [记录 · native](../measurements/2026-12-31-iteration.json) · [来源 1](https://learn.microsoft.com/en-us/windows/win32/api/windows.data.pdf.interop/nf-windows-data-pdf-interop-ipdfrenderernative-renderpagetosurface)

### 跨帧布局与输入

GPUI 已保留布局节点。应用只刷新变化的投影和视口，组合输入推迟解析。 复查条件为同一文本重新排版、热切标签或缩放后的命中出现变化。

[实现 · LayoutCache](../../crates/violet-editor/src/viewport/cache.rs) · [验证 · cached_object_positions_match_the_hit_map_after_wrapping](../../crates/violet-editor/src/viewport/inline.rs) · [记录 · qa](../measurements/2026-12-29-workstation-0.2.0.json) · [来源 1](https://zed.dev/blog/this-month-in-gpui-2026-11) · [来源 2](https://xi-editor.io/docs/rope_science_05.html) · [来源 3](https://xi-editor.io/docs/rope_science_12.html)

### 扫描与回访的缓存淘汰策略

固定字节预算进行五种策略模拟，运行时保留原有按年龄回收。 复查条件为不同真实访问序列都减少可见等待，管理开销保持可控。

[实现 · simulate](../../benchmarks/replay.py) · [验证 · test_bytes_never_exceed_budget_even_after_resize](../../benchmarks/test_replay.py) · [记录 · simulations](../measurements/2026-12-31-replay.json) · [来源 1](https://pdl.cmu.edu/PDL-FTP/Storage/FIFOqueues-SOSP23_abs.shtml) · [来源 2](https://www.usenix.org/conference/nsdi24/presentation/zhang-yazhuo) · [来源 3](https://arxiv.org/abs/2610.21035) · [来源 4](https://github.com/koreader/koreader/blob/master/frontend/document/doccache.lua)

### 文件名、正文与目录清单

共享短期目录清单，名称检索不打开正文，批量改动采用新鲜遍历。 复查条件为目录变更后的结果不一致，或底层文件读取量增加。

[实现 · PathCache](../../crates/violet-workspace/src/review/paths.rs) · [验证 · directory_snapshot_never_reuses_contents_or_paused_entries](../../crates/violet-workspace/src/review/tests.rs) · [记录 · workspace_and_input](../measurements/2026-12-31-quick-io.json) · [来源 1](https://burntsushi.net/ripgrep/) · [来源 2](https://zed.dev/blog/nerd-sniped-project-search)

### 超长轨迹分段与偏移合并

异步扫描保持原序。合并偏移时只生成新表，旧快照无需填满所有事件页。 复查条件为事件数量、长字段或编辑分布改变峰值分配。

[实现 · moved](../../crates/violet-document/src/data/trajectory/events.rs) · [验证 · flattening_offsets_does_not_populate_the_prior_snapshot](../../crates/violet-document/src/data/trajectory/events.rs) · [记录 · qa](../measurements/2026-12-29-workstation-0.2.0.json) · [来源 1](https://lemire.me/blog/2021/09/25/new-release-of-the-simdjson-library-version-1-0/)

### 语法表和启动页布局

采用无损语法表查找。专用启动排序保留为显式实验。 复查条件为代码页驻留成为启动主开销，且有同构建训练数据。

[实现 · pack_sparse](../../tools/grammar_tables.py) · [验证 · main](../../tools/test-tables.py) · [记录 · tree_sitter](../measurements/2026-12-31-quick-io.json) · [来源 1](https://chromium.googlesource.com/chromium/src/+/refs/heads/main/docs/orderfile.md) · [来源 2](https://research.google/pubs/propeller-a-profile-guided-relinking-optimizer-for-warehouse-scale-applications/) · [来源 3](https://nnethercote.github.io/perf-book/compile-times.html)

### 有限时间内的性能判定

两轮只作筛查。按噪声追加配对，保留不确定结论。 复查条件为换平台或构建配置后，先重放新环境的完整序列。

[实现 · assess](../../tools/lab/desktop.py) · [验证 · test_frozen_statistics_and_short_pairs](../../benchmarks/test_replay.py) · [记录 · startup](../measurements/2026-12-31-replay.json) · [来源 1](https://kar.kent.ac.uk/33611/) · [来源 2](https://arxiv.org/abs/2501.12878) · [来源 3](https://arxiv.org/abs/2611.01255) · [来源 4](https://rustc-dev-guide.rust-lang.org/profiling/with-rustc-perf.html)

### Markdown 解析器和文档更新各花多少

首轮保留当时的解析器，复用连续文本定位相邻事件。局部更新继续使用，现由原生引擎解析。 复查条件为大文档第一遍解析、临时分配或跨段更新在真实负载中成为主要等待。

[实现 · SourceLines](../../crates/violet-document/src/source_lines.rs) · [验证 · bold_initial_paragraphs_reparse_locally_until_structure_changes](../../crates/violet-document/src/incremental/tests.rs) · [记录 · document](../measurements/2027-01-01-markdown.json) · [来源 1](https://docs.rs/crate/pulldown-cmark/0.13.6) · [来源 2](https://spec.commonmark.org/0.31.2/#right-flanking-delimiter-run) · [来源 3](https://docs.rs/ropey/1.6.1/ropey/str_utils/index.html)

### 一次按键为什么会让一整份文档重新解析

先验证源码范围和块依赖，再更新局部语义。直接去掉方括号检查会漏掉表外引用。 复查条件为标题密度导致更新时间上升，或普通输入反复触发完整重算。

[实现 · container_update](../../crates/violet-document/src/incremental/update.rs) · [验证 · table_dependency_regression](../../crates/violet-document/src/incremental/tests.rs) · [记录 · prior](../measurements/2027-01-01-markdown-engine.json) · [来源 1](https://xi-editor.io/docs/rope_science_12.html) · [来源 2](https://github.github.com/gfm/#tables-extension-)

### 编辑了两千个段落，内存为什么涨了五倍

热行展开，停止输入后压回不可见页。分散编辑的冷态估算与完整重建一致。 复查条件为长链接或图片混排使冷态账本超过完整重建的 1.25 倍。

[实现 · cold_slice](../../crates/violet-document/src/incremental/cold.rs) · [验证 · detached_page_compaction_tracks_offsets_after_newlines](../../crates/violet-document/src/incremental/tests.rs) · [记录 · cost](../measurements/2027-01-01-markdown-engine.json) · [来源 1](https://docs.rs/ropey/1.6.1/ropey/struct.Rope.html)

### 如何让 Markdown 从任意位置恢复解析

用可信容器边界和稀疏检查点在本地 Markdown 中恢复投影。100 MiB 临时笔记通过保存和重开检查。 复查条件为大文档接近阈值时频繁切换策略，或连续长容器经常只能显示源码。

[实现 · Atlas](../../crates/violet-markdown-native/src/atlas.rs) · [验证 · roots_protect_fenced_code_loose_lists_and_remote_definitions](../../crates/violet-document/src/windowed/tests.rs) · [记录 · large](../measurements/2027-01-01-markdown-engine.json) · [来源 1](https://spec.commonmark.org/0.31.2/#precedence) · [来源 2](https://docs.rs/ropey/1.6.1/ropey/struct.Rope.html)

### 从 6,251 行解析器到 Strelitzia 自研内核

历史试用的混排完整构建较慢。经过文档层改造后，原生内核已用于全部构建。 复查条件为混排构建和长期驻留都出现稳定优势，并通过更广泛的输入与桌面检查。

[实现 · Parser](../../crates/violet-markdown-native/src/lib.rs) · [验证 · rope_and_string_match_across_utf8_boundaries](../../crates/violet-markdown-native/src/contracts.rs) · [记录 · summary](../measurements/2027-01-01-markdown-engine.json) · [来源 1](https://docs.rs/crate/pulldown-cmark/0.13.6) · [来源 2](https://spec.commonmark.org/0.31.2/) · [来源 3](https://github.github.com/gfm/)

### 为什么纯解析相近，完整构建却更慢

借用原始行表，按容器闭合事件直接写紧凑页。混排构建峰值降低，保留量的改善由两种引擎共享。 复查条件为多行引用、大量图片或跨页修改使完整构建和视口重投影再次成为瓶颈。

[实现 · commit](../../crates/violet-document/src/incremental/assemble.rs) · [验证 · packed_styles_survive_edits_page_shifts_and_cooling](../../crates/violet-document/src/incremental/tests.rs) · [记录 · primary](../measurements/2027-01-01-markdown-profile.json) · [来源 1](https://docs.rs/ropey/1.6.1/ropey/struct.Rope.html) · [来源 2](https://github.com/VioletStrelitzia/Strelitzia/tree/88ab9089c8e3f1321297463b649d3d442d3b5fd2)

### 两套 Markdown 引擎如何证明行为一致

双引擎实验现已归档。冻结两边一致的结果，继续核对连续文本、Rope、增量与完整重算。 复查条件为遇到未匹配事件、悬空链接、错误映射或保存内容变化。

[实现 · compare](../../tools/lab/markdown.py) · [验证 · partial_edits_never_emit_unbalanced_or_out_of_bounds_tokens](../../crates/violet-markdown-native/src/contracts.rs) · [记录 · validation](../measurements/2027-01-01-markdown-engine.json) · [来源 1](https://docs.rs/crate/pulldown-cmark/0.13.6) · [来源 2](https://github.com/VioletStrelitzia/Strelitzia/actions/runs/53122629740)

### 一次回车如何改变默认选择

开发版先切换，保留长引用与表格的边界用例。单一内核取代双构建选项。 复查条件为发现真实语义差异、选区错位，或在目标平台出现可重复的交互回退。

[实现 · Tail](../../crates/violet-markdown-native/src/containers.rs) · [验证 · nested_tables_stop_at_the_first_missing_container_prefix](../../crates/violet-markdown-native/src/contracts.rs) · [记录 · compatibility](../measurements/2027-01-01-markdown-default.json) · [来源 1](https://github.com/VioletStrelitzia/Strelitzia/tree/b4d3fe0a840a590f75f4f0d47ebc8b2dc0983b80) · [来源 2](https://github.github.com/gfm/)

### 冻结历史语义，保留单一原生内核

开发、Full、Lite 和打包配置均移除参考构建。1,619 条固定签名与新输入的差分各有覆盖边界。 复查条件为出现未解释的事件差异、位置偏移或内容损失时暂停发行并缩减反例。

[实现 · signature](../../tools/lab/markdown.py) · [验证 · test_frozen_signatures_cover_inputs_and_every_state](../../benchmarks/test_markdown.py) · [记录 · compatibility](../measurements/2027-01-02-markdown-latency.json) · [来源 1](https://github.com/VioletStrelitzia/Strelitzia/tree/3b2dc1e0cee6aef200ef413e0e25a85d99605a49)

### 解析、绘制、提交和外部像素

X11 按需提前刷新。嵌套 Wayland 未见可信单次加速。两条路径都消除了停滚后仅由高输入频率触发的重复提交。 复查条件为物理桌面能提供稳定呈现反馈，或高刷新率、热限制与窗口恢复出现漏画。

[实现 · InputGate](../../tools/frame_input.rs) · [验证 · test_presentation_is_not_assigned_to_a_discarded_or_superseded_frame](../../benchmarks/test_markdown.py) · [记录 · synthetic](../measurements/2027-01-02-markdown-latency.json) · [来源 1](https://docs.rs/crate/gpui/0.3.0/source/src/window.rs) · [来源 2](https://docs.rs/crate/gpui_platform_linux/0.3.0/source/src/linux/x11/client.rs) · [来源 3](https://wayland.app/protocols/presentation-time)

### 两千行只有一个段落时，解析器在等什么

只在可信行边界交付已确定的事件。视图从原文借用普通文字，完整语义接口仍保留所有文字。 复查条件为开放作用域、持续引用或超长单行再次造成不可接受的队列峰值。

[实现 · rich_lines](../../crates/violet-markdown-native/src/inline.rs) · [验证 · batching_matches_one_pass_between_and_across_inline_scopes](../../crates/violet-markdown-native/src/inline/tests.rs) · [记录 · kernel](../measurements/2027-01-02-text-kernel.json) · [来源 1](https://spec.commonmark.org/0.31.2/#inlines) · [来源 2](https://docs.rs/ropey/1.6.1/ropey/struct.Rope.html)

### 一份定义，几千次引用

引用定义提前结束，比较键只做必要转换。新表与原有 1,606 个非恒等映射相同。 复查条件为Unicode 标准升级或长标签中残留的目标复制成为瓶颈。

[实现 · key](../../crates/violet-markdown-native/src/fold.rs) · [验证 · default_case_folding_matches_every_scalar](../../crates/violet-markdown-native/src/fold.rs) · [记录 · validation](../measurements/2027-01-02-text-kernel.json) · [来源 1](https://www.unicode.org/Public/18.0.0/ucd/CaseFolding.txt) · [来源 2](https://spec.commonmark.org/0.31.2/#link-label) · [来源 3](https://docs.rs/unicase/2.10.0/unicase/struct.UniCase.html)

### 一次退格应该删掉几个字节

光标、选词和排版共用扩展字素规则。上游作为测试对照，图形依赖保持独立。 复查条件为出现区域指示符、组合字、跨叶片位置或缩放下的错误。

[实现 · grapheme_starts](../../crates/violet-core/src/grapheme.rs) · [验证 · unicode_18_official_breaks_match_layout_and_cursor_in_both_directions](../../crates/violet-core/src/grapheme/tests.rs) · [记录 · desktop](../measurements/2027-01-02-text-kernel.json) · [来源 1](https://www.unicode.org/reports/tr29/tr29-49.html) · [来源 2](https://www.unicode.org/Public/18.0.0/ucd/auxiliary/GraphemeBreakTest.txt)

### 收拢被反复编译的循环

把变化收束在回调入口，Linux Full 减少 624 KiB。检查了目录、代码构建和 SFTP 请求的结果与生命周期。 复查条件为新平台、热点调用或调用次数变化使间接分派的成本增加。

[实现 · complete](../../crates/violet-workspace/src/sftp/native.rs) · [验证 · shared_runtime_preserves_borrowed_results_timeout_and_cancellation](../../crates/violet-workspace/src/sftp/native.rs) · [记录 · programs](../measurements/2027-01-02-text-kernel.json) · [来源 1](https://rustc-dev-guide.rust-lang.org/backend/monomorph.html) · [来源 2](https://docs.rs/tokio/latest/tokio/runtime/struct.Runtime.html)

### 一列日期需要一个完整的历法库吗

在固定的 19 字节缓冲区内完成 Excel 序号显示，两套起算日逐日对照 Jiff。 复查条件为需要负日期、通用日历或自定义格式时重新判断显示边界。

[实现 · display](../../crates/violet-document/src/sheets/office/serial.rs) · [验证 · exhaust_calendar_against_previous_date_arithmetic](../../crates/violet-document/src/sheets/office/serial.rs) · [记录 · kernel](../measurements/2027-01-02-text-kernel.json) · [来源 1](https://support.microsoft.com/en-us/office/date-systems-in-excel-e7fe7167-48a9-4b96-bb53-5612a800b487) · [来源 2](https://learn.microsoft.com/en-us/troubleshoot/microsoft-365-apps/excel/wrongly-assumes-1900-is-leap-year)

### 后台结果回来，是否需要排整屏

匹配相邻版本和受影响行，保留其余行的投影。长段落只在几何和断行依据都能验证时复用前缀。 复查条件为字体回退、断行规则、表格命中发生变化或实测刷新范围变大。

[实现 · accept_local_parse](../../crates/violet-editor/src/viewport/cache.rs) · [验证 · local_replacement_keeps_unrelated_rows_and_rebases_their_hit_maps](../../crates/violet-editor/src/viewport/cache.rs) · [记录 · desktop](../measurements/2027-01-02-layout-search.json) · [来源 1](https://www.unicode.org/reports/tr14/) · [来源 2](https://xi-editor.io/docs/rope_science_12.html)

### 一个迟迟不闭合的左括号

验证未闭合作用域的后缀，无法提前定论时保留紧凑槽。延迟闭合仍有解包成本。 复查条件为持续跨段强调或超宽行成为主要延迟来源。

[实现 · Spool](../../crates/violet-markdown-native/src/inline/spool.rs) · [验证 · late_closure_preserves_clipped_aliases_raw_text_normalized_atoms_and_offsets](../../crates/violet-markdown-native/src/inline/tests.rs) · [记录 · scopes](../measurements/2027-01-02-layout-search.json) · [来源 1](https://spec.commonmark.org/0.31.2/#links) · [来源 2](https://spec.commonmark.org/0.31.2/#emphasis-and-strong-emphasis)

### 连续改一个字段会搬动多少事件

按已验证的字段边界合并位移。宽记录只在当前字段选择时建立带冲突检查的临时目录。 复查条件为交替修改不同字段占多数，或出现反复触发慢路径的协议。

[实现 · moved](../../crates/violet-document/src/data/trajectory/events.rs) · [验证 · repeated_edits_compose_offsets_without_materializing_history](../../crates/violet-document/src/data/trajectory/events.rs) · [记录 · records](../measurements/2027-01-02-layout-search.json) · [来源 1](https://www.rfc-editor.org/rfc/rfc8259#section-4) · [来源 2](https://jsonlines.org/)

### 搜索「统学」为什么还能找到「统计学」

用汉字顺序筛除不可能的候选，榜单沿用既有分数。磁盘与内存缓冲区共用跨块行扫描。 复查条件为模糊匹配器版本、Unicode 折叠或 Rope 分行合约变化。

[实现 · path_scorer](../../crates/violet-workspace/src/lib.rs) · [验证 · han_filter_and_fast_graphemes_preserve_path_scores](../../crates/violet-workspace/src/lib.rs) · [记录 · search](../measurements/2027-01-02-layout-search.json) · [来源 1](https://docs.rs/nucleo-matcher/0.3.1/nucleo_matcher/pattern/struct.Pattern.html) · [来源 2](https://docs.rs/memchr/2.8.4/memchr/memmem/struct.Finder.html)

### 从排版指令到公式像素

直接画入透明表面，按需导出 PNG。排版复用比例无关的几何，蒙版复用精确设备坐标。 复查条件为RaTeX、字体或光栅库升级，以及混合透明度或裁剪出现差异。

[实现 · paint](../../crates/violet-document/src/math/raster.rs) · [验证 · transparent_formula_pixels_match_the_locked_renderer_at_four_densities](../../crates/violet-document/src/math/raster/tests.rs) · [记录 · formulas](../measurements/2027-01-02-reader-raster.json) · [来源 1](https://docs.rs/crate/ratex-render/0.1.16/source/src/renderer.rs) · [来源 2](https://docs.rs/tiny-skia/0.12.0/tiny_skia/struct.Pixmap.html)

### 让常用公式躲过一次顺序扫描

共享昂贵键，实际复用设置访问位，按像素和数量逐项回收。限制高清裁剪的累计字节。 复查条件为频繁交替大图或多窗口共享贴图时重新审查真实阻塞与驱逐成本。

[实现 · ClockCache](../../crates/violet-core/src/clock.rs) · [验证 · pressure_spares_revisited_assets_without_pinning_or_double_releasing](../../crates/violet-core/src/clock.rs) · [记录 · formulas](../measurements/2027-01-02-reader-raster.json) · [来源 1](https://www.usenix.org/conference/nsdi24/presentation/zhang-yazhuo) · [来源 2](https://github.com/koreader/koreader/blob/master/frontend/document/doccache.lua)

### 书页上大部分地方没有墨

每 64 个像素保留常色、稀疏覆盖、灰度或完整彩色。可见首页直接上传，避免重复持有。 复查条件为连续翻页时展开开销明显、低内存设备的真实驻留上升或采用原生灰度纹理。

[实现 · PackedPage](../../crates/violet-reader/src/pixels/packets.rs) · [验证 · late_tint_promotes_one_packet_instead_of_the_whole_page](../../crates/violet-reader/src/pixels/packets.rs) · [记录 · packets](../measurements/2027-01-02-reader-raster.json) · [来源 1](https://blog.mozilla.org/nnethercote/2014/02/07/a-slimmer-and-faster-pdf-js/) · [来源 2](https://netpbm.sourceforge.net/doc/ppm.html)

### 旋转过的纸和已经旋转过的字

使用页面实际栅格宽高校验文字框的归一化分母，同时保留提取顺序和原始坐标。 复查条件为更换 PDF 或文字提取后端、出现不同裁剪原点或不等比缩放。

[实现 · WordPlane](../../crates/violet-reader/src/text.rs) · [验证 · rotated_tiles_match_the_visible_page](../../crates/violet-app/src/tex/engine.rs) · [记录 · validation](../measurements/2027-01-02-reader-raster.json) · [来源 1](https://manpages.debian.org/unstable/poppler-utils/pdftotext.1.en.html) · [来源 2](https://manpages.debian.org/unstable/poppler-utils/pdftoppm.1.en.html)

### 搜索词增长以后，还有哪些页必须再读

只将已证实的字面未命中用于进一步细化，命中页复用已核对的文字框。 复查条件为非字面查询、OCR、归一化或文件代次语义发生变化。

[实现 · QueryPlan](../../crates/violet-reader/src/text/refine.rs) · [验证 · longer_query_skips_misses_and_empty_scans_without_losing_late_hits](../../crates/violet-app/src/tex/text/search.rs) · [记录 · validation](../measurements/2027-01-02-reader-raster.json) · [来源 1](https://github.com/mozilla/pdf.js/blob/master/web/pdf_find_controller.js)

### 两块重叠裁剪的采样反例

保留整块高清渲染。相同页、同一像素密度、不同裁剪原点的蒙版重叠区可能不同。 复查条件为后端能保证全页采样一致并通过蒙版、旋转和裁剪对照。

[实现 · covers](../../crates/violet-app/src/tiles.rs) · [验证 · mask_overlap](../../benchmarks/pdf_pages.py) · [记录 · crop](../measurements/2027-01-02-reader-raster.json) · [来源 1](https://manpages.debian.org/unstable/poppler-utils/pdftoppm.1.en.html)

### 末行才闭合，何时能交付第一个标记

独立尾部闭符可提前交付，真实的换行事件允许紧凑存储物理行。跨界语法保留常规配对。 复查条件为扩大可提前闭合的语法范围或改变行内屏蔽与分隔符规则。

[实现 · terminal](../../crates/violet-markdown-native/src/inline/terminal.rs) · [验证 · a_certified_terminal_delivers_without_spooling_and_keeps_ranges](../../crates/violet-markdown-native/src/inline/tests.rs) · [记录 · stages](../measurements/2027-01-02-scope-streaming.json) · [来源 1](https://spec.commonmark.org/0.31.2/#emphasis-and-strong-emphasis) · [来源 2](https://spec.commonmark.org/0.31.2/#links)

### 让正文和图表共享字体栈

Linux 调优 Full 省 989,184 B。24 组窗口和 12 组图表对照一致。短测没有证实输入或滚动提速。 复查条件为升级字体、字形光栅库或 SVG 解析器时，复查四条依赖边、字形和混排换行。

[实现 · verify](../../tools/font_profile.py) · [验证 · main](../../tools/test-font-profile.py) · [记录 · programs](../measurements/2027-01-02-font-stack.json) · [来源 1](https://docs.rs/crate/cosmic-text/0.19.0/source/src/shape.rs) · [来源 2](https://docs.rs/crate/harfrust/0.12.0/source/src/hb/face.rs) · [来源 3](https://docs.rs/crate/swash/0.2.11/source/Cargo.toml) · [来源 4](https://docs.rs/crate/usvg/0.49.0/source/src/text/layout.rs)

### 图片从解码器走到上传队列

常规 RGB8 预览在最终缓冲里扩宽。Linux WGPU 单帧上传借用同一份像素，六组主题切换未再上传图片。进程 PSS 变化方向不一。 复查条件为修改图像颜色转换、帧保留期限或图集上传机制时重放跨主题图像和 PDF 裁剪。

[实现 · widen](../../crates/violet-editor/src/media/raster.rs) · [验证 · gray_widening_keeps_the_unread_suffix_intact](../../crates/violet-editor/src/media/raster/tests.rs) · [记录 · views](../measurements/2027-01-02-image-storage.json) · [来源 1](https://docs.rs/crate/image/0.25.10/source/src/io/image_reader_type.rs) · [来源 2](https://docs.rs/crate/gpui_renderer_wgpu/0.3.0/source/src/wgpu_atlas.rs)

### 相同的类型为什么仍有两份代码

统一切片后仍有两个消费库生成 JPEG 主循环。把连续内存入口放回编解码库后，三个主循环保留一份。 复查条件为更换 Rust、链接器、image、TIFF、resvg 或 JPEG 库后，复查符号、元数据和实际图像。

[实现 · prepare](../../tools/jpeg_profile.py) · [验证 · gray_jpeg_in_a_tiff_strip_and_rgb_jpeg_in_svg_keep_their_pixels](../../crates/violet-editor/src/media/raster/tests.rs) · [记录 · sizes](../measurements/2027-01-02-image-storage.json) · [来源 1](https://docs.rs/crate/zune-jpeg/0.5.17/source/src/decoder.rs) · [来源 2](https://docs.rs/crate/tiff/0.11.3/source/src/decoder/image.rs) · [来源 3](https://docs.rs/crate/resvg/0.49.0/source/src/image.rs) · [来源 4](https://docs.rs/crate/image/0.25.10/source/src/codecs/jpeg/decoder.rs)

### 把语法动作和位置分开保存

九套稠密表从 1,421,880 B 降到 578,992 B。七套大表的稠密状态前瞻枚举短测耗时降约 13% 至 26%。完整解析与增量编辑时间接近。 复查条件为语法或运行时升级、选择器超出一字节、偏移超出两字节、解析或编辑出现可重复回退时重验。

[实现 · dense_palette](../../tools/grammar_tables.py) · [验证 · palette_boundaries](../../tools/test-tables.py) · [记录 · table](../measurements/2027-01-02-action-tables.json) · [来源 1](https://docs.rs/crate/tree-sitter/0.27.3/source/src/language.h) · [来源 2](https://docs.rs/crate/tree-sitter/0.27.3/source/src/language.c)

---

根据 [catalog.toml](catalog.toml) 生成。更新方法见[证据治理](../engineering/research.md)。
