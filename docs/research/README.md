# 研究地图 · Research atlas

[技术手册](../README.md) · [架构](../architecture.md) · [离线仪表板](../performance/dashboard.html) · [English](../engineering/english.md)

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
| [R8 单通道纹理](rendering.md#从灰度缓存到纹理) | E2 | 试验 | `cargo test --locked -p violet-app --test indirect reader_gray8 -- --ignored --nocapture` |
| [Windows 直接图形表面](rendering.md#windows-上少一次往返) | E2 | 试验 | `cargo test --locked -p violet-app --test reader_windows -- --ignored --nocapture` |
| [跨帧布局与输入](text-editing.md#二一帧里到底做了什么) | E2 | 部分采用 | `python3 -B tools/dev.py check edit` |
| [扫描与回访的缓存淘汰策略](caching.md) | E2 | 试验 | `python3 -B tools/dev.py replay` |
| [文件名、正文与目录清单](search.md) | E2 | 采用 | `python3 -B tools/dev.py check search` |
| [超长轨迹分段与偏移合并](search.md#轨迹为什么需要两种分段) | E2 | 采用 | `python3 -B tools/dev.py check trace` |
| [语法表和启动页布局](binary-size.md) | E3 | 部分采用 | `python3 -B tools/dev.py doctor` |
| [有限时间内的性能判定](evaluation.md) | E2 | 采用 | `python3 -B tools/dev.py replay --history` |
| [Markdown 解析器和文档更新各花多少](text-editing.md#五重写-markdown-解析器能省多少) | E2 | 部分采用 | `cargo run --locked --release -p violet-document --example markdown_cost -- --heap` |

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

离屏验证 256 级灰度和不透明度，应用仍在显示时转换成 BGRA。 复查条件为GPUI 普通图像支持独立亮度纹理，并能验证跨平台裁剪与设备恢复。

[实现 · expand](../../crates/violet-reader/src/pixels.rs) · [验证 · reader_gray8_samples_are_opaque](../../crates/violet-app/tests/indirect.rs) · [记录 · gray](../measurements/2026-12-31-reading-research.json) · [来源 1](https://github.com/linebender/vello/blob/main/ARCHITECTURE.md) · [来源 2](https://docs.rs/wgpu/latest/wgpu/enum.TextureFormat.html)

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

保留 pulldown-cmark，复用连续文本定位相邻事件，扩大独立段落的局部重算范围。 复查条件为大文档第一遍解析、临时分配或跨段更新在真实负载中成为主要等待。

[实现 · SourceLines](../../crates/violet-document/src/source_lines.rs) · [验证 · bold_initial_paragraphs_reparse_locally_until_structure_changes](../../crates/violet-document/src/incremental/tests.rs) · [记录 · document](../measurements/2027-01-01-markdown.json) · [来源 1](https://docs.rs/crate/pulldown-cmark/0.13.6) · [来源 2](https://spec.commonmark.org/0.31.2/#right-flanking-delimiter-run) · [来源 3](https://docs.rs/ropey/1.6.1/ropey/str_utils/index.html)

---

根据 [catalog.toml](catalog.toml) 生成。更新方法见[证据治理](../engineering/research.md)。
