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
    doc --> native["violet-markdown-native · containers / windows"]
    native --> contract
    contract --> core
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

[公共接口](../crates/violet-markdown/src/lib.rs)包含不可变输入、事件、源码范围、块索引和工作量。[原生解析器](../crates/violet-markdown-native/src/lib.rs)通过[叶片游标](../crates/violet-markdown/src/cursor.rs)读取 Rope，用显式容器栈和可取消的稀疏扫描确定语法范围。文档层统一处理中文标点等产品规则。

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

开发与发行配置共用同一个 Markdown 内核。[ADR 011](decisions/README.md#adr-011原生-markdown-成为唯一运行路径--采用)记录了兼容性基线与发版边界。[调优构建](research/text-editing.md#六解析只用-01-ms为什么敲字还要等一帧)在 Linux 平台层处理帧节奏，文档更新只提交带版本的快照。

页和块有不同的边界。每页最多 128 行，语义块可以跨页。局部编辑先确认依赖和稳定出口，页整理只重写可重建的数据。大于 20 MiB 的本地 Markdown 在自研试用版中额外维护[稀疏检查点](research/markdown-resume.md)。窗格请求保留自己的视口和原文锚点。同文档已有重任务时，仅保留最新待执行请求。

[原生字素边界](../crates/violet-core/src/grapheme.rs)供光标、按词移动、选择和编辑器行内折行复用。Unicode 属性表随应用分发，完整样本及上游迭代器只用于这一层的测试。ICU 负责断行机会。Markdown 的完整事件流与[视图专用事件](research/markdown-engine.md#两千行只有一个段落时解析器在等什么)共享同一套词法和结构状态。

[专用模块决策](decisions/README.md#adr-013按实际调用边界自研专用模块--采用)记录了保留第三方引擎的范围。大型循环只在请求边界区分不同回调，避免为每个调用点复制整套代码。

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

## 排版指令和设备表面

~~~mermaid
flowchart TD
    Font["正文字体与显示密度"] --> Grid["字号、基线与像素边界"]
    Source["原式、模式、配色"] --> Plan["窗口持有不可变 TeX 计划"]
    Plan --> Grid
    Grid --> Mask["覆盖率、透明色与位图字形"]
    Mask --> Formula["透明 RGBA 表面"]
    File["PDF 页面"] --> Native["系统后端处理页面语义"]
    Native --> Pack["预读和回切的可逆像素"]
    Native --> First["可见页就绪位图"]
    Pack --> First
    Formula --> GPUI["GPUI 按需上传"]
    First --> GPUI
    Words["原始文字框"] --> Plane["按实际页面校准归一化"]
    First --> Plane
    Plane --> Annotation["选择与批注图层"]
~~~

- `violet-core` 提供纯内存的有界二次机会缓存，外部句柄由调用方释放。
- `violet-document` 将数学布局与设备绘制分开。`violet-editor` 负责抗锯齿合并、颜色传递与纹理请求。
- `violet-reader` 只解释验证过的页面像素和文字坐标。`violet-app` 拥有后端进程、图像任务与窗格交付。书籍切换不会把文档句柄或任务塞进像素组。
- [设计取舍](decisions/README.md#adr-014设备相关的工作留在最后一步--采用) · [像素与范围合约](engineering/testing.md#公式与阅读缓存)
