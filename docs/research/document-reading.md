# 一张 PDF 页面究竟需要多少内存？

[研究地图](README.md) · [图像表示](../../crates/violet-reader/src/pixels.rs) · [匿名测量](../measurements/2026-12-31-reading-research.json) · [实验台](../performance/dashboard.html)

有一张纸，源文件里每个采样点只占一位，把它缩小到窗口里，字边却出现了 18 种亮度。省内存的第一步是决定在哪个阶段保留哪一种表示。

## 一　沿着一行像素走

原书可能使用 DCT、CCITT 或 JBIG2，也可能用数百条绘制指令组织字体、图形和透明度。渲染完成后，Linux 的 Poppler 可以通过管道给出 P6。这里每个像素占三个字节，图形接口所需的不透明 BGRA 则占四个。

~~~text
PDF 对象与绘制指令
        │  Poppler，保留页面矩阵与颜色语义
        ▼
   RGB 条带，每次至多 4,096 个像素
        ├── 当前可见 ──────→ BGRA8 上传缓冲
        └── 预读且完全灰度 → Gray8 ──进入视口──→ BGRA8
                                              │
                                      另绘批注与选择
~~~

<a id="pdf-gray"></a>
### 保留颜色的判据

单通道可逆，当且仅当每个像素的三个通道相等且完全不透明。对 8 位 RGB，条带内累计 `(r ^ g) | (b ^ g)`。任何一个像素非零都要保留彩色。末尾首次出现颜色时，把前面的灰度前缀展开，再继续读彩色条带。测试刻意把唯一的颜色变化放在最后一个像素上。

对于一张 912 × 1,200 的页图，四通道需要 4,377,600 B，单通道需要 1,094,400 B。两张相同的四通道底图已经超过 8 MiB 的回切预算。两张单通道只占约 2.09 MiB。

| 匿名样本 | 单页像素 | 两页 BGRA8 | 两页 Gray8 |
|---|---:|---:|---:|
| 灰度 JPEG 扫描 | 799 × 1200 | 7.32 MiB | 1.83 MiB |
| 文字排版 | 862 × 1200 | 7.89 MiB | 1.97 MiB |
| CCITT 蒙版 | 912 × 1200 | 8.35 MiB | 2.09 MiB |

[六页合计](../measurements/2026-12-31-reading-research.json)从 23.56 MiB 变成 5.89 MiB，是像素表示的换算。活跃图像、渲染子进程、纹理、分配器与其他文档仍然有独立的开销。三本书的封面都需要彩色。

[Mozilla 的 PDF.js 内存调查](https://blog.mozilla.org/nnethercote/2014/02/07/a-slimmer-and-faster-pdf-js/)展示了延迟展开扫描图的收益。这里保留的是抗锯齿之后的灰度。直接恢复为一位会重新制造锯齿。应用的 [PageImage](../../crates/violet-app/src/tex/surface.rs) 进入显示态时替换缓存表示，避免长时间保留两份像素。

### 为什么不直接提取 JPEG

简单的 `q cm Do Q` 也会受到当前坐标系、遮罩、解码数组、ICC 和裁剪框的影响。真实文字样本的一页 MediaBox 是 541 × 754 pt，可见裁剪区域约 524 × 737 pt。把图像当整页会导致选择坐标产生系统性偏差。默认路径让完整渲染器解释文件，PageTraits 只记录已经验证的像素特性。更专门的压缩图像解码需要通过旋转、遮罩、透明和叠印夹具后再启用。

<a id="pdf-text"></a>
## 二　从连续汉字回到原文

[Poppler 的文字框](https://manpages.debian.org/unstable/poppler-utils/pdftotext.1.en.html)可能把一个中文词拆成多个对象。对一份样本重放旧规则，三个页面分别有 4、2、2 个不同的三字片段被人为插入的空格拆散。它们在布局输出中属于同一行。

[SearchText](../../crates/violet-reader/src/text.rs)保存折叠大小写后的 UTF-8 文本及每个原始文字框的起始偏移。根据相邻框的垂直重叠、水平距离和字符类型选择空格、换行或直接连接。命中后以两次有序边界查找恢复首尾框。复制、摘录与搜索共用拼接函数。参考 [PDF.js 的索引映射](https://github.com/mozilla/pdf.js/blob/master/web/pdf_find_controller.js)。

检索每批至多 16 页。第一批命中可以立即交付，后续批次受取消令牌和查询编号约束。命中页的文字框共享一个最多 32 页、2 MiB 的缓存。超预算页面仍可按需读取。扫描件没有文字层时提供框选。竖排、复杂分栏、跨行中文断句和句内连字符仍有无法自动消歧的情况。

这里还有一个容易漏掉的尺度问题。把横坐标除以纸宽、纵坐标除以纸高后，5 pt 的横向间隙和 10 pt 的字高已经不在同一单位。把归一化间隙乘以纸宽与纸高之比，就能重新得到 0.5 个字高。合成测试把同一行分别放在 300 × 900、600 × 600 和 900 × 300 的页面上，5 pt 应连接，9 pt 应保留间隔。文字框持有固定长度的字符串，省去可变容量字段，使用其中的空间记录宽高比。

用下列命令可以在自己的一页 PDF 上比较普通文字输出和文字框索引。探针只报告汉字三元组数、原有空格规则遗漏数、能回映到多个原框的数量。没有中文或没有文字层的页面可以得到零个样本。[三页短测](../measurements/2026-12-31-iteration.json)中，原有 4、2、2 个遗漏全部找回。这里核对的是提取和定位，真实窗口只另外抽查了其中一个结果。

~~~sh
sh tools/quick-pdf --text "$PDF" 1
cargo test --locked -p violet-reader page_aspect
~~~

<a id="portable-reference"></a>
## 批注如何跟着笔记迁移

把笔记复制到另一台机器后，磁盘的盘符、挂载点、用户名都可能改变。笔记使用 [CommonMark 链接](https://spec.commonmark.org/0.31.2/#links)，同库目标按[相对引用](https://www.rfc-editor.org/rfc/rfc3986#section-4.2)写入。跨库链接的首段 `@books` 是应用约定。其他 Markdown 阅读器可以显示链接文字，解析书库别名还需要应用和目标设备的本地映射。

一个链接有三种定位精度。先匹配源文件和批注身份，其次使用页内框或章节文字范围，最后只打开页或章。文件版本变化时先询问，避免把旧框误画到新书上。电子书正文和 PDF 使用不同坐标，两者共享同一个[打开请求](../../crates/violet-workbench/src/lib.rs)。异步打开过程中如果笔记已经关闭或换代，旧请求不能抢走焦点。

[迁移实验](../engineering/testing.md#批注笔记迁移与回跳)在同一台 Linux 机器移动合成书库并换一个进程打开笔记，检查本机别名与回跳。这个实验没有模拟云同步、跨操作系统的字体差异或外部阅读器。

<a id="pdfium-v1"></a>
## 三　边缘的 872 个差异

对仓库内的 [Spiral 示例](../example/Spiral/Spiral-study.pdf)渲染第一张纸，固定为 994 × 1,200。从 (210, 280) 取 128 × 128，与同一引擎直接渲染该区域的结果比较。

| 向外扩展 | 0 px | 4 px | 16 px | 64 px |
|---|---:|---:|---:|---:|
| PDFium 153，不同 BGRA 通道值 | 872 | 410 | 0 | 0 |
| Poppler 26.01，不同 RGB 通道值 | 0 | 0 | 0 | 0 |

这是各引擎自身的像素一致性检查。16 像素只在这份样例上消除了差异，不能推导出通用最小边界。实际模块仍处于试验阶段。PDFium 的[接口约束](https://pdfium.googlesource.com/pdfium/+/refs/heads/main/public/fpdfview.h)要求串行调用，探针使用[渐进渲染](https://pdfium.googlesource.com/pdfium/+/refs/heads/main/public/fpdf_progressive.h)并检查取消、缓冲区长度和释放。

~~~sh
python3 -B benchmarks/pdf_pages.py
sh tools/quick-pdf
cargo test --locked -p violet-reader --lib
cargo run --locked -p violet-reader --example pdfium_probe -- "$PDFIUM_LIBRARY"
~~~

最后一条需预先设置可信 PDFium 动态库的绝对路径。探针不自动发现或下载引擎。页面采用合成数据。实际项目仍使用系统后端。

**下一次决策**　[MuPDF DisplayList](https://mupdf.readthedocs.io/en/latest/reference/javascript/types/DisplayList.html)能为反复缩放的复杂矢量页保留指令，但会延长图形资源寿命。[Hayro](https://github.com/LaurenzV/hayro)提供 Rust 只读解析和独立解码器。两者先比较同一页面重复缩放的工作量、持有字节与异常文档处理成本，再考虑模块化。
