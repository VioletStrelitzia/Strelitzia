# 从一次按键到一个像素

[架构](../architecture.md) · [源文本](../../crates/violet-core/src/lib.rs) · [视口](../../crates/violet-editor/src/viewport.rs)

在一份空白笔记中插入三行引用。编辑结束时，光标应落在第三行末尾，屏幕顶部应留在第一行。若两者复用同一种偏移变换，就会出现一个古怪的现象。剪贴板里可以复制出全部内容，眼前却只剩空白。

## 一　同一个字节位置的两种语义

设在第 0 字节插入 88 个字节。光标跟随新内容移到 88，视口锚点留在 0。对原位置之前的修改，两者都按字节差值平移。这是锚点的左右亲和性。

[可运行用例](../../crates/violet-workbench/src/lib.rs)覆盖了插入位置恰好等于可见行首的情况。文档内编辑和新增 Markdown 引用共用 `viewport_anchor`。撤销时保留修改对应的选择和保存序列。

~~~sh
cargo test --locked -p violet-workbench insertion_at_view_start
cargo test --locked -p violet-core --lib
~~~

<a id="frame-reuse"></a>
## 二　一帧里到底做了什么

~~~mermaid
sequenceDiagram
    participant IME as Input / IME
    participant Text as Buffer
    participant View as Viewport
    participant Job as Parser
    participant GPU as GPUI
    IME->>View: 标记临时文本及选择
    IME->>Text: 确认一个编辑事务
    Text->>View: 变化区间和字节差
    Text->>Job: 快照与版本
    View->>GPU: 复用未改变的字形
    Job-->>View: 验证版本与取消标记
    View->>GPU: 仅更新需要替换的结果
~~~

平台输入接口使用 UTF-16，Rope 的事务使用 UTF-8 字节，屏幕命中依赖字形簇。汉字、组合符号、双向文字和 Emoji 的边界不能通过固定倍数换算。预编辑文字暂存在独立 Rope 中。组合期间到期的非必要解析释放计时状态，取消或提交后的正常渲染重新接管。

[Xi 的增量折行](https://xi-editor.io/docs/rope_science_05.html)和[最小失效](https://xi-editor.io/docs/rope_science_12.html)提出把文本的变化区间传到布局层。[GPUI 的跨帧布局](https://zed.dev/blog/this-month-in-gpui-2026-11)则保留了布局节点及未变化的文字测量。这里应先利用已有缓存。

如果连续几次改动都局限于各自的一行且行号不变，`Pending::dirty_rows` 列出这些行，未涉及的普通行保留投影。遇到跨行替换、模式切换、组合输入或解析版本变化时保守重算。跨行表格和公式需要额外检查整个分组。长段落内部仍按现有字形算法折行，任意段落的差分换行保留为后续研究。

## 三　让返回旧标签变得安全

同一段文字可以共享已排好的字形，但链接目标、偏移、选区和当前行必须重新绑定。两个文档都出现“导读”，其链接有可能指向完全不同的文件。

检查 [复用条件](../../crates/violet-editor/src/viewport/cache.rs) 与 [命中映射](../../crates/violet-editor/src/viewport/inline.rs)。使用 `cargo test --locked -p violet-editor --lib` 验证混排、公式、字形、重用和点击边界。输入工作量可由 `python3 -B tools/dev.py check edit` 返回的 `shaped` 观察。

## 四　必须区别的终点

按键送达、视口回调、GPU 提交、合成器反馈和实际像素变化有不同的起点和终点。时间区间有重叠。短测只给出窗口回调数据。需要用户可见延迟时，使用[屏幕观察器](../../benchmarks/visible.py)，并把显示后端、图形驱动和采样间隔一起记录。
