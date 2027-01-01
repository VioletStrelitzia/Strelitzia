# 为什么更快的渲染反而让阅读更慢？

[研究地图](README.md) · [操作记录](../measurements/2026-12-31-linux-try.json) · [两页对照](../measurements/2026-12-31-reading-research.json)

读者刚跳到第 44 页时，第 45 页什么时候画完通常无关紧要。如果把两页的总耗时作为唯一指标，就很容易优化错方向。

<a id="pdf-batch"></a>
## 两条时间线

~~~text
独立请求    ├── 第 44 页 ──┤ 读者开始阅读 ├── 第 45 页 ──┤
合并请求    ├── 首张像素 ── 等待末段 ─┤ 读者开始阅读 ├─┤
~~~

Linux 上使用同一套 Poppler 26.01.0、长边 1200 像素。在三本本机资料中分别选择第 44、45 页。合批、独立、独立、合批，各两次取平均。计时终点包括完整首张 P6 到达和读完两张并确认进程结束。输出逐字节一致。

| 页面 | 首张独立 / 合批 | 两张独立 / 合批 |
|---|---:|---:|
| JPEG 扫描 | 36.69 / 54.04 ms | 73.95 / 58.44 ms |
| 文字及插图 | 45.27 / 75.57 ms | 101.83 / 81.15 ms |
| CCITT 蒙版 | 50.56 / 70.41 ms | 100.84 / 74.83 ms |

完整首张数据晚到约 17–30 ms。额外观察发现，末段数据的交付会受输出缓冲影响。即使减少缓冲，后续页仍可能被白白解码。样本量小，不能据此承诺任何窗口首绘指标。

**决定**　首次可见页面单独请求。连续后台预读保留为候选，在换向和取消场景重新评估。合成实验 `python3 -B benchmarks/pdf_pages.py` 检查同样的两条计时边界。不同机器不要求复现相同的快慢关系。

<a id="pdf-motion"></a>
## 在读者前面留多大一块

当前页面跳转进入前台队列，预读沿滚动方向优先。以短期速度乘近期解码时间估计移动距离，快速滚动时控制预读分辨率，停下来后再补高清。保留底图，高清裁剪对齐到 128 像素，并在不超过单块上限时增加外延。若下一次平移仍在当前图块内部，直接复用。

[PDF.js 的优先级](https://github.com/mozilla/pdf.js/blob/master/web/pdf_rendering_queue.js)及[局部高清区域](https://github.com/mozilla/pdf.js/blob/master/web/pdf_page_detail_view.js)启发了请求次序。实际实现见[调度](../../crates/violet-reader/src/viewport.rs)和[裁剪缓存](../../crates/violet-app/src/tiles.rs)。已有近邻结果如果位于屏外，不刷新整窗。

首轮还比较了 800 和 1200 像素。按面积换算，800 只用约 44% 的像素，解码时间却未同比下降。固定降清晰度会惩罚静止阅读，因此保留初始 1200，只有可见范围和设备缩放已知后才调整预读。

Linux 通过带取消检查的管道读取图片，失效时终止本次创建的子进程组，并回收进程。旧的请求编号仍需校验。后端成功退出不意味着用户还需要该帧。

<a id="r8-upload"></a>
## 从灰度缓存到纹理

让 0–255 的所有灰度值分别通过 R8Unorm 纹理和计算着色器，再读回 BGRA 字节。Intel RPL-S 和 Mesa llvmpipe 两条 Vulkan 路径在本机均通过。灰度表示亮度，输出 alpha 必须为 255。直接把同一字节喂给字形覆盖率会产生错误的透明边缘。

~~~sh
cargo test --locked -p violet-app --test indirect reader_gray8 -- --ignored --nocapture
~~~

[离屏检查](../../crates/violet-app/tests/indirect.rs)验证了格式及通道运算。主程序尚未改用 R8 绘制页面。还要核对图集污染、纹理回收、缩放过滤和颜色空间。[Vello 的结构](https://github.com/linebender/vello/blob/main/ARCHITECTURE.md)值得研究稀疏几何和 CPU/GPU 的职责划分。

<a id="win-surface"></a>
## Windows 上少一次往返

默认由系统将页面写到 PNG 流，读取后再解码。[RenderPageToSurface](https://learn.microsoft.com/en-us/windows/win32/api/windows.data.pdf.interop/nf-windows-data-pdf-interop-ipdfrenderernative-renderpagetosurface)允许向 DXGI 表面绘制。[Windows 探针](../../crates/violet-app/tests/reader_windows.rs)使用 WARP 验证 R8 回读和示例页直接输出。它不依赖真实桌面，也不能代替真实显卡的耗时、显存和设备恢复验证。

~~~powershell
cargo test --locked -p violet-app --test reader_windows -- --ignored --nocapture
~~~

在 [Windows Server 2025 托管任务](https://github.com/VioletStrelitzia/Strelitzia/actions/runs/52992013891/job/164076683981)中，WARP 完成了两项离屏检查。R8 纹理的 256 个原始字节全部一致。系统 PDF 接口将示例首页绘制到 400 × 483 的 BGRA 表面，按驱动行距回读后能找到深色与浅色的不透明像素。这项检查能发现空白帧或接口失败，还不能证明它与现有 PNG 路径逐像素一致。下一步应在同台真实设备比较裁剪、旋转、透明和失效恢复，再讨论是否切换渲染路径。

**复查条件**　连续两页之间能稳定停留，切换标签后文字与批注不偏移。若高清补齐时间缩短却带来额外空白、失焦或驻留增长，则撤回候选。

<a id="math-surface"></a>
## 从排版指令到公式像素

在一段中文里写 `P(x,y)`。P 的高度由正文字体的大写高度校准，括号、逗号、x 与 y 的相对位置由 TeX 决定。要减少响应时间，最先要分清哪些量本来就没有变化。

~~~mermaid
flowchart LR
    Raw["表达式、行内或独立、配色"] --> Plan["不可变 DisplayList，单位 em"]
    Plan --> Grid["字号、密度、共同基线"]
    Grid --> Paths["线条、路径与字形"]
    Paths --> Mask["覆盖率或预乘彩色像素"]
    Mask --> Canvas["透明画布"]
    Canvas --> Editor["窗口覆盖率校正与 BGRA"]
    Canvas --> Export["显式 PNG 导出"]
~~~

### 两种坐标，两种复用

[排版计划](../../crates/violet-document/src/math/plans.rs)以表达式原文、显示模式和配色区分。首轮建好盒子以后，换字号不必再解析。每次新栅格仍然计算字体比例、像素网格与上下边界。旧实现逐个修改显示指令的 y 坐标，新实现只在设备变换前按同一精度加上同一个垂直偏移。上升部与下降部各自向外取整，文档逻辑高度和半像素进位规则保留。

[字形蒙版](../../crates/violet-document/src/math/raster/mask.rs)的条件更严格。源字体代次、字体、字形、字号和精确设备坐标都属于键。命中后先核对目标画布的裁剪范围。轮廓的浮点取整会影响边缘，不能随意把相差整像素的坐标当成同一键。完全不透明的前景只需要每个采样点的覆盖率，颜色在叠加时给出。半透明前景保留四通道和颜色键，彩色 Emoji 单独保存解码后的图像。透明画布就地去预乘，显式导出才运行 PNG 编码器。

原先 [ratex-render 0.1.16](https://docs.rs/crate/ratex-render/0.1.16/source/src/renderer.rs) 只给出 PNG。窗口已经有像素，先编码再通过图像库解码没有显示收益。现在由 [Violet 的绘制入口](../../crates/violet-document/src/math/raster.rs)承接显示列表。RaTeX 仍负责语法、布局、字形映射和字体。直线、矩形、混合规则、系统字体降级与安全测试参考了锁定源码，保留[上游署名和许可](../../THIRD_PARTY_NOTICES.md)。资源上限在画布分配前检查。窗口预览最多 8,388,608 像素，显式 PNG 最多 16,777,216 像素。

### 在相同画面上计时

[合成探针](../../crates/violet-document/examples/measure/kernel.rs)每组绘制 16、19、22、26 四个字号，比较旧版 PNG 编解码、直接绘制和直接绘制加排版复用。三条路径都已预热字形。四次轮换正反顺序，每次取四个计时的中位数，最后对四个中位数再取中位数。另开分配计数轮次。[完整数字](../measurements/2027-01-02-reader-raster.json)

| 内容 | PNG 往返 μs | 直接绘制 μs | 复用排版 μs | 原始 → 复用后堆峰值 B |
|---|---:|---:|---:|---:|
| 坐标 | 364.7 | 74.5 | 49.8 | 119,900 → 40,916 |
| 分式与根号 | 701.1 | 173.5 | 117.2 | 358,807 → 107,852 |
| 求和恒等式 | 2,616.8 | 600.3 | 420.7 | 1,332,203 → 599,220 |

这里的 PNG 参照用旧渲染器和直接 PNG 解码，省去了格式探测。计时截止到取得透明像素，未计窗口排版、纹理上传及显示。缓存命中时，整组分配次数分别从 622、1,294、3,736 降到 24。当前样本的常驻计划估算为 7,227 B，字形像素为 124,232 B，另计容器和字体。

[像素合约](../../crates/violet-document/src/math/raster/tests.rs)覆盖 16 种行内输入、两种配色、四档密度，共 128 组。另有独立公式、透明叠色、大小画布切换、远距虚线、畸形字体和过大尺寸。Linux 合成输入和旧版逐字节一致。用实际 GPUI 窗口核对三种模式和四档缩放，共 12 份 RGB 摘要一致。字体版本、渲染库或图形后端变更时重跑。遇到像素偏差时按表达式定位，禁止针对单个字母添加补偿。

<a id="mask-overlap"></a>
## 只补一条新露出的区域，为什么有时拼不回来

一种候选策略在平移时保留旧高清图块，只让 Poppler 渲染新露出的窄条。比较三本书的副本时，在同一张扫描页上发现 79,914 个 RGB 通道字节不同。差异分布在重叠区域内部，随裁剪原点变化，增加外延也不能稳定消除。

可以用[独立的合成蒙版](../../benchmarks/pdf_pages.py)复现。生成 1,200 × 1,600 的 1 位图像，铺到 450 × 600 的纸上。目标栅格为 1,696 × 2,399，取两块宽 1,104、高 1,312 的区域，纵向原点分别为 256 和 960。对齐同一 608 行进行比较。

~~~sh
python3 -B benchmarks/pdf_pages.py --mask-overlap
~~~

[Poppler 26.01.0 的观测](../measurements/2027-01-02-reader-raster.json)中，2,013,696 个重叠通道字节有 150,366 个不同，影响 405 行。这足以否定在该路径上无条件拼接的前提，尚不能仅凭输出判断具体是后端的哪一步采样。不同后端出现零差异也应原样记录。

保留当前底图和等待期间的局部显示。已有图块完整覆盖时直接复用，覆盖不足时重新请求整块。下一轮若能保证整个页面共用采样原点，复查这一用例、彩色页和旋转页后再考虑条带合成。
