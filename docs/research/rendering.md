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
