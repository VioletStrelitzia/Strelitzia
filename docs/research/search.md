# 一个目录，四种读取方式

<a id="workspace-scan"></a>
[目录清单](../../crates/violet-workspace/src/review/paths.rs) · [流式匹配](../../crates/violet-workspace/src/review/scan.rs) · [使用说明](../workspace.md)

按 Ctrl+P 时需要路径，输入正文查询后才需要字节。查找声明还要解析代码，改动预览则必须检查磁盘身份和可写性。沿着这四步决定什么时候可以停下来。

| 请求 | 能共享的部分 | 需要新鲜数据的部分 |
|---|---|---|
| 快速打开与名称 | 相对路径、目录范围、取消状态 | 路径排名及跳转目标 |
| 正文搜索 | 同一份短期目录清单 | 缓冲区快照或重新读取文件 |
| 声明与反向链接 | 清单及已打开文档 | 符号、标题与引用位置 |
| 替换、改名和失效检查 | 规则、路径语义和原文位置 | 重新遍历并校验实际目标 |

[Zed 的项目检索调查](https://zed.dev/blog/nerd-sniped-project-search)把界面延迟和遍历开销分开。[ripgrep 的实现分析](https://burntsushi.net/ripgrep/)展示了多种输入策略的适用范围。Strelitzia 当前选择 64 KiB 分块。文件尾出现无效 UTF-8 或 NUL 时，先前的正文命中必须全部撤回，因此在整文件验证成功后才向窗口发布。名称结果独立返回。

多根目录共享 4 MiB 的路径预算和 2 秒时效。扫描中途取消或超过预算的清单不能被当作完整结果。文件事件、F5、暂停与恢复使清单失效。未监听目录中的外部变化有可能在短时效内暂未出现。写操作始终重新核对文件。短测只统计完成读取的本地块，不能等价成物理磁盘流量。

### 暂停是否会被搜索唤醒

在一次[隔离会话](../measurements/2026-12-31-iteration.json)中，恢复两个暂停目录和一个活动的合成目录。观察三个根目录的 Linux inotify 打开和读取事件。快速打开、按正文检索和刷新后，计数依次为 0、0、7。手动恢复第二个目录后，新增 0、2、0。事件可能合并，且无法覆盖元数据查询。这里能确认两个入口的行为不同，不能推算磁盘总流量。已打开的书页不在这项检查内。

<a id="jsonl-pages"></a>
## 轨迹为什么需要两种分段

读取阶段按完整的 JSONL 记录边界拆分任务，合并时恢复字节、事件、轮次和配对顺序。符合条件的大文件在初始读取中可以先展示前十条事件的片段。完整校验仍然需要原文。[分段解析](../../crates/violet-document/src/data/trajectory/lines.rs)

编辑阶段使用共享事件表及偏移变化页。一次字段编辑可能改变后面所有事件的字节位置。若第十三次改动需要合并前面的偏移，直接读取旧表索引会把旧表的所有惰性页面也填满。现在按原始数据块复制并应用偏移，前一快照仍然可以撤销。[偏移合并](../../crates/violet-document/src/data/trajectory/events.rs)

这与 [simdjson 的按需物化](https://lemire.me/blog/2021/09/25/new-release-of-the-simdjson-library-version-1-0/)有相通之处。原始记录和未知字段不能因为预览被截短而改变。数据表同样只加载所选工作表或预览范围，具体限制见[数据视图](../data-views.md)。

~~~sh
cargo test --locked -p violet-workspace --lib --no-default-features review::
cargo test --locked -p violet-document --lib trajectory
python3 -B tools/dev.py check search
~~~

**复查条件**　从热目录搜索相同词，比较目录遍历次数、工作区实际打开的文件、读取块与用户可见耗时。暂不为所有项目建立持久索引，避免后台常驻开销和目录暂停时的隐式访问。
