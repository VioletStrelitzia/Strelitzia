# Strelitzia · 技术手册

[使用手册](../MANUAL.zh-CN.md) / [English guide](engineering/english.md) / [架构](architecture.md) / [研究地图](research/README.md) / [离线实验台](performance/dashboard.html)

从一个可观察到的问题读起。每篇文章都给出最小实验、实现位置和不适合继续优化的条件。本文对应 main 上的 0.3 开发工作，已发布的 [0.2.7 r2](../SOURCE.md) 可以单独复核。

| 从这里开始 | 一道值得动手验证的问题 |
|---|---|
| [一张 PDF 页面究竟需要多少内存？](research/document-reading.md) | 一位压缩蒙版经过缩放，为什么需要保存 18 级灰度？ |
| [从一次按键到一个像素](research/text-editing.md) | 光标应该右移，为什么第一行要留在原处？ |
| [48 MiB 里装下了一座工作站](research/binary-size.md) | 只读段少了约 1 MiB，程序为何只小了 0.79 MiB？ |
| [为什么更快的渲染反而让阅读更慢？](research/rendering.md) | 用户等的是第一张可读页，还是最后一个后台任务？ |
| [如何在两分钟内发现一次性能退化](research/evaluation.md) | 两轮配对会有多少次把快慢方向看反？ |

## 文档内核

同一份 1 MiB 混排笔记，删掉最后一条链接，屏幕和索引能否同时变对？从下面的一个问题开始。需要复算时，用[对照实验说明](engineering/testing.md#markdown-原生内核)和[首版交互报告](performance/markdown-engine.html)。新一轮的[耗时和内存对照](performance/dashboard.html#markdown)可以逐项切换。

| 专题 | 可以复查的现象 |
|---|---|
| [一次按键为什么会让一整份文档重新解析](research/markdown-edits.md) | 标题修改只送入 37 字节，表格的一个括号却能扩大重算范围 |
| [编辑了两千个段落，内存为什么涨了五倍](research/markdown-memory.md) | 同一段反复改与分散修改的保留量差异 |
| [如何让 Markdown 从任意位置恢复解析](research/markdown-resume.md) | 检查点、跨区引用和 100 MiB 的可编辑视口 |
| [两千行只有一个段落](research/markdown-engine.md#两千行只有一个段落时解析器在等什么) | 哪些字节可以直接借用，哪些事件已经可以分批交付 |
| [一次退格应该删掉几个字节](research/text-editing.md#七一次退格应该删掉几个字节) | 把 Unicode 18 的扩展字素规则应用到 Rope 与屏幕命中 |
| [收拢被反复编译的循环](research/binary-size.md#收拢被反复编译的循环) | 为什么修正调用边界有时比删除依赖更省空间 |
| [解析、绘制和实际呈现](research/text-editing.md#六解析只用-01-ms为什么敲字还要等一帧) | 为什么解析只用 0.1 ms，敲字还要等一帧 |
| [从 6,251 行解析器到 Strelitzia 自研内核](research/markdown-engine.md) | 同一份笔记，为什么连续字符串和 Rope 的耗时不同 |
| [为什么纯解析相近，完整构建却更慢](research/markdown-engine.md#为什么纯解析相近完整构建却更慢) | 追踪 120,344 个事件，分开复查行定位、临时分配与文档保留量 |
| [一次回车如何改变默认选择](research/markdown-validation.md#一次回车如何改变默认选择) | 用真实笔记副本检查多行语法、输入延迟与十标签回访 |
| [两套 Markdown 引擎如何证明行为一致](research/markdown-validation.md) | 四路文档差分、三种视图与四档缩放的像素对照 |

## 阅读路线

**第一次改代码**　[准备环境](engineering/development.md) → [从现象找代码](development.md) → [测试口径](engineering/testing.md) → [提交与发行](engineering/distribution.md)

**研究工作站**　[依赖和生命周期](architecture.md) → [编辑事务](internals/editing.md) → [渲染与阅读](internals/reading.md) → [后台与资源](internals/runtime.md) → [目录与查询](internals/workspace.md) → [模块](internals/modules.md)

**审查一个结论**　[研究治理](engineering/research.md) → [架构决策](decisions/README.md) → [缓存模拟](research/caching.md) → [检索与大文件](research/search.md) → [可复现的历史数据](performance/README.md)

## 使用界面

[书籍、批注与引用](reading.md) · [工作区和 Git](workspace.md) · [数据视图](data-views.md) · [轨迹](trajectories.md) · [代码运行](modules.md) · [SSH](ssh.md) · [数学排版](typography.md) · [品牌](brand.md)

旧测试、旧截图和已被替代的实验继续保留。读性能数字之前请先确认程序摘要、系统、样本量和计时终点。
