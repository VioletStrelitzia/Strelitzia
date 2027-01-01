# 实验与测量

[打开离线实验台](dashboard.html) · [研究地图](../research/README.md) · [历史实验编年](../performance.md) · [公开记录清单](../research/public.sha256)

在本机克隆中用浏览器打开 `dashboard.html`。无需服务器、网络字体或在线脚本。GitHub 的 HTML 文件页只展示源码。选择样本切换像素换算，切换第一张与两张完整页的计时终点，改变模拟缓存容量或按技术决定筛选研究。

| 记录 | 能回答的问题 | 不能推出的结论 |
|---|---|---|
| [专用内核与本体大小](../measurements/2027-01-02-text-kernel.json) | 长段落分批、引用、字素、日期列、代码复用与真实副本回调 | 常量空间保证、所有平台的驻留和物理显示延迟 |
| [输入到呈现](../measurements/2027-01-02-markdown-latency.json) · [时间线](../research/text-editing.md#六解析只用-01-ms为什么敲字还要等一帧) | 调度、视口、GPU 提交、外部像素、同一程序开关对照及输入法 | 物理扫描输出、真实 GNOME 与 Windows 延迟 |
| [Markdown 双引擎原始记录](../measurements/2027-01-01-markdown-engine.json) · [交互报告](markdown-engine.html) | 四路差分、完整和局部解析、窗口投影、取消、堆和两平台体积 | 物理屏幕延迟、未测语法的绝对等价和 Windows 消费设备性能 |
| [Markdown 分析与单行修改](../measurements/2027-01-01-markdown.json) | 事件解析、文档构建、临时堆分配与局部重算的成本 | 从按键到屏幕的延迟、整机峰值、替换解析器能省下的确切体积 |
| [新阅读实验](../measurements/2026-12-31-reading-research.json) | 灰度表示、合批、裁剪、阅读操作与开发程序体积 | 完整启动达标率、真实 GPU 占用 |
| [开发循环与平台证据](../measurements/2026-12-31-iteration.json) | 两次热缓存检查、中文回映、跨库引用、暂停目录、Linux 程序大小与 Windows 离屏渲染 | 发行版性能、物理磁盘总流量、独立显卡速度 |
| [模拟与历史重放](../measurements/2026-12-31-replay.json) | 同输入更换缓存策略，或更换配对样本量 | 任何新程序的真实交互耗时 |
| [Linux 试用版](../measurements/2026-12-31-linux-try.json) | 首张可见、缩放、切换和暂停范围的短测 | 全平台尾延迟 |
| [输入与读取](../measurements/2026-12-31-quick-io.json) | 申请的堆字节、目录复用和后端渲染 | 程序 PSS |
| [0.2.0 正式验收](../performance-0.2.0.html) | 14 项历史目标和慢样本 | 0.3 当前性能 |
| [Windows 记录](../windows.md) | Wine 和已有平台验证范围 | 未测真实设备的数据 |

数据索引收录原有实验和新的已审查文件。请使用[证据分级](../engineering/research.md)解释各自口径。
