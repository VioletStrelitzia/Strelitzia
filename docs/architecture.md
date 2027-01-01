# Strelitzia 的内部结构

[技术手册](README.md) · [English](engineering/english.md) · [关键决策](decisions/README.md)

窗口里的文件树可以暂停，打开的正文可以继续编辑，页面图像又随时可能被淘汰。三者的生命周期不同。要理解一次切换，先问**谁拥有不能丢失的内容，谁只保存可以重算的结果**。

## 依赖方向

箭头从调用者指向依赖。省略通用第三方库、测试依赖和跨平台条件。完整关系可用 `cargo tree --locked -p violet-app --depth 1` 查看。

~~~mermaid
flowchart TD
    app["violet-app · GPUI / OS / jobs"] --> bench["violet-workbench · views / navigation"]
    app --> editor["violet-editor · layout / hit testing"]
    app --> fs["violet-workspace · filesystem / Git"]
    app --> read["violet-reader · pixels / text / anchors"]
    app --> doc["violet-document · parsers / projections"]
    bench --> core["violet-core · Rope / history"]
    bench --> read
    editor --> doc
    editor --> core
    doc --> records["violet-records · schema / events"]
    doc --> core
    doc --> contract["violet-markdown · events / block index"]
    doc -. md-native .-> native["violet-markdown-native · containers / windows"]
    native --> contract
    contract --> core
    contract -. md-reference .-> ref["pulldown-cmark 0.13.6"]
    fs --> core
    records --> core
    records --> modules["violet-modules · versioned ABI"]
    fs --> modules
    doc --> modules
    ssh["SSH module"] --> fs
    tr["Trajectory module"] --> records
~~~

[工作站库](../crates/violet-workbench/src/lib.rs)接收视图位置、文件能力和事件身份。窗格几何使用逻辑像素，滚动句柄由宿主传入。它不调用 GPUI，也不读文件。输入与派生状态分离可对照 [rust-analyzer 的架构](https://rust-analyzer.github.io/book/contributing/architecture.html)。

[阅读器库](../crates/violet-reader/src/lib.rs)描述页图、文字、坐标、批注和引用。格式解析仍由 `violet-document` 负责。进程、GPUI 纹理、系统 PDF 对象和异步提交留在宿主。独立库可以在没有窗口、驱动或实际书籍的环境里运行合约测试。

## 从原文到视口

[公共接口](../crates/violet-markdown/src/lib.rs)包含不可变输入、事件、源码范围、块索引和工作量。宿主二选一编译。参考适配器使用连续文本。自研版用[叶片游标](../crates/violet-markdown/src/cursor.rs)直接访问 Rope，使用显式容器栈和可取消的稀疏扫描。两条路径都把源范围交给文档层，中文补充规则只在这里执行一次。文档层不把两套解析器同时链接进宿主。

~~~mermaid
flowchart LR
    E["Change 集合"] --> P["Pending · 原文锚点"]
    P --> B["完整容器与依赖"]
    B --> I["事件消费与块拼接"]
    I --> R["不可变页、标题、折叠"]
    R --> V["视口投影与命中"]
    V -->|需要更多区域| Q["按文档合并请求"]
    Q --> B
    V -->|需要可见高亮| H["Tree-sitter 相对范围"]
    H --> V
~~~

普通开发构建选择自研 Markdown，发行脚本仍选择参考引擎。两个引擎不会在同一个宿主内相互兜底。[切换依据](decisions/README.md#adr-010开发版默认自研正式包保留参考引擎--采用)记录了真实副本上的验证和未覆盖场景。

页和块有不同的边界。每页最多 128 行，语义块可以跨页。局部编辑先确认依赖和稳定出口，页整理只重写可重建的数据。大于 20 MiB 的本地 Markdown 在自研试用版中额外维护[稀疏检查点](research/markdown-resume.md)。窗格请求保留自己的视口和原文锚点。同文档已有重任务时，仅保留最新待执行请求。

## 状态归属

| 所有者 | 持有 | 失效条件 |
|---|---|---|
| 文档实例 | Rope、历史、摘要、保存序列、批注集合 | 关闭或重载时换代。改名保留同一编辑历史 |
| 窗格 | ViewId、选区、横移、折行和历史位置 | 替换窗格后旧请求不得移动焦点 |
| 阅读挂载 | 章节、阅读进度、标注文件标识 | 换章或重开时验证内容与范围 |
| PDF 预览 | 可见页、邻页、高清裁剪、渲染令牌 | 换页取消旧请求，隐藏时回收图块 |
| 工作区 | 根目录、暂停范围、短期目录快照 | 监听通知、手动刷新、暂停或恢复 |
| 写入线程 | 写入序列、目标身份、预期摘要 | 界面只接收符合条件的确认 |

单窗口目前有一条独立 PDF 预览通道。PDF 与另一栏 Markdown 可以同时显示。两本 PDF 并排独立滚动、同一电子书的两个独立章节还需要进一步解耦。不要把这两项标成已交付。

## 一次引用的往返

~~~mermaid
sequenceDiagram
    participant R as Reader
    participant W as Workbench
    participant M as Markdown
    participant F as File worker
    R->>W: 选择、位置、批注和书籍版本
    W->>W: 检查对侧是否可编辑
    W->>M: 一次插入，必要时新建草稿
    M->>M: 保留撤销和未保存状态
    M->>W: 打开引用
    W->>W: 相对路径或本机别名，检查暂停范围
    W->>F: 确认路径和文档
    F-->>W: 回传请求号和来源视图
    W->>R: 验证版本，恢复页码和位置
~~~

布局、命中和高亮共享同一组坐标。普通 Markdown 的字节范围、表格单元格、轨迹事件、书籍章节和 PDF 归一化页框各有自己的定位方式。只有明确的源码跳转可以强制切到源码。

## 开发时怎样保持边界

- 改变分栏策略，先在 `violet-workbench` 写状态转换测试。用 [桌面检查](../tools/lab/desktop.py)验证焦点和实际绘制。
- 增加文件格式，先确定读写权限、预算与降级规则。只读资料通过可编辑草稿进入笔记。
- 新后端先在[实验入口](../crates/violet-reader/examples/pdfium_probe.rs)验证尺寸、取消和结果。业务库不自动发现动态库。
- 改变缓存或测量口径时更新[研究记录](engineering/research.md)，历史样本按原程序继续解释。
