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

## 阅读路线

**第一次改代码**　[准备环境](engineering/development.md) → [从现象找代码](development.md) → [测试口径](engineering/testing.md) → [提交与发行](engineering/distribution.md)

**研究工作站**　[依赖和生命周期](architecture.md) → [编辑事务](internals/editing.md) → [渲染与阅读](internals/reading.md) → [后台与资源](internals/runtime.md) → [目录与查询](internals/workspace.md) → [模块](internals/modules.md)

**审查一个结论**　[研究治理](engineering/research.md) → [架构决策](decisions/README.md) → [缓存模拟](research/caching.md) → [检索与大文件](research/search.md) → [可复现的历史数据](performance/README.md)

## 使用界面

[书籍、批注与引用](reading.md) · [工作区和 Git](workspace.md) · [数据视图](data-views.md) · [轨迹](trajectories.md) · [代码运行](modules.md) · [SSH](ssh.md) · [数学排版](typography.md) · [品牌](brand.md)

旧测试、旧截图和已被替代的实验继续保留。读性能数字之前请先确认程序摘要、系统、样本量和计时终点。
