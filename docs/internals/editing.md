# 从文本到事务

[编辑内核](../../crates/violet-core/src/lib.rs) · [撤销记录](../../crates/violet-core/src/history.rs) · [增量解析](../../crates/violet-document/src/incremental.rs)

原文存放在 Rope 中。没有变化时，快照复用同一批叶节点。替换涉及多个区间时，先统一验证 UTF-8 边界、排序、交叠和源版本，再进入提交阶段。跨文件预览逐文档形成一次事务，保存由用户另行触发。

### 三种位置

- 字节位置用于正文变更、搜索和保存。
- UTF-16 单元用于系统输入接口。组合期间的 Rope 仍然是临时态。
- 折行位置和字形簇用于绘制、命中与方向键。逻辑宽度和设备像素必须明确换算。

编辑锚点与光标存在不同的插入亲和性。[工作站](../../crates/violet-workbench/src/lib.rs)用 `viewport_anchor` 保持可见首行，光标使用 `translate`。未改变的可视行按样式和几何条件复用，链接和命中范围仍属于自己的文档。

### 三种版本

`DocumentVersion` 由实例与编辑版本组成。关闭再打开同一路径必须换代。撤销历史另有保存序列，回到保存点可以恢复干净状态。磁盘摘要用于检测外部修改，任何一项都不能替代另外两项。

单个短改动的插入和删除都不超过 24 字节时，保存局部逆操作和选择。大段或多光标修改沿用共享快照。参见[按键到像素](../research/text-editing.md)和[几何检查](../typography.md)。

### 代码块中的位置

[块滚动](../../crates/violet-editor/src/viewport/scroll/code.rs)只测量已排版的行。同一块在一次绘制中使用统一的水平偏移，短行也随长行移动。相邻块以各自的起始行标识。非活动块只在当前视口内保留最近 32 个位置，关闭文档后不写入会话。文本版本、字号或窗格宽度变化会使旧的宽度测量失效。

绘制和命中使用同一行原点。代码块很高时，轨道停靠在可见范围底部，末行进入窗口后，轨道随块末尾移动。光标跟随时扣除轨道高度。超过常规行长上限的内容仍按字符窗口读取。正文、源码和表格继续使用各自的宽度与滚动规则。

### 块与页的两种边界

[块索引](../../crates/violet-markdown/src/blocks.rs)保存子树的字节、行和块总数。常见跨度使用 16 位，超长跨度升级为 32 位。稳定身份属于语法块。每页 128 行只负责存储行标记，不能把页界当作 Markdown 边界。

[更新路径](../../crates/violet-document/src/incremental/update.rs)先检查独立行，再检查完整容器。局部预算是 64 KiB 和 64 个块，无法证明安全时由工作线程全量解析。换行时保留未变更片段的原坐标，通过行和字节偏移访问。表格链接须验证前后两版的方括号与独立行内链接范围。修改宽度样本时，视口重新测量内容变化的列。

连续编辑保留展开行。输入停止 500 ms 后，后台每次最多处理四个冷页，并在页之间检查 1 ms 时间预算。单个页的整理可能跨过该时间点。可见行不参与整理。提交时复查文档、版本和不可变快照。回收权重不计仍由可编辑 Rope 持有的正文。

### 核对局部更新

在仓库根目录使用 `python3 -B tools/dev.py md-replay`。七组编辑都和重新解析的文档逐行核对。另一次分散编辑将 2,048 个段落从紧凑状态转为展开，再比较压回后的权重。`python3 -B tools/dev.py md-diff --quick` 使用固定种子的编辑历史。完整检查从已校验的上游源码包中提取原始输入。详细结果只保存在本机的 `target/lab/markdown`。

### 可见块与绘制

首次分析长笔记时，[解析任务](../../crates/violet-app/src/jobs/edits.rs)先发布已越过可见区的完整顶层容器，再发布语义和围栏高亮。原文先进入缓冲区。视图保留行锚点和行内偏移。候选输入、文件换代或过期的请求会阻止预览替换。参考适配器创建时仍有一次不可中断的首遍扫描。

在长笔记的渐进呈现路径中，视口外的代码围栏暂存语言和相对位置，窗格真正进入该区间后才执行高亮查询。增删换行会调整待执行范围，再次检查原文身份后才可提交。[围栏缓存](../../crates/violet-document/src/syntax/fences.rs)用语言、正文摘要和实际字节核对复用条件。块内高亮用相对位置，最近的一棵小语法树可以接收编辑。每个工作线程只保留有限个结果。长段落的折行只在来源文字、断行上下文和字形几何完全匹配时才沿用旧边界。复杂双向文本沿用平台字形顺序。

工作区导航用磁盘身份、摘要和缓冲区版本核对语义缓存。每窗口上限 8 MiB，参与非活动资源的总预算。暂停检查先于文件读取。查找同一目标的不同锚点可以共用标题集合。

### 双引擎开发

默认主程序选择 `md-reference`。试用构建选择 `--no-default-features --features full,md-native`。在参考版额外指定 `md-trial` 即可使用独立试用配置。两个试用程序用 `--markdown-engine`、`--profile-name` 分别核对引擎和用户目录名。正式版的默认设置路径保持原样。

[自研解析器](../../crates/violet-markdown-native/README.md) 把容器压在显式栈上。语法表仅覆盖字符实体和 Unicode 分类。两个独立探针各自计算完整与增量文档。驱动器核实各自的依赖、特性与程序摘要后，才发送同一份编辑历史。除了可见文字，还比较块的字节范围、行区间、链接计数、标题与脚注、光标进入和离开标记时的投影及位置映射。表格最后一个链接被删除时，计数必须归零。

```sh
python3 -B tools/dev.py quick markdown
python3 -B tools/dev.py check markdown
python3 -B tools/dev.py md-replay
python3 -B tools/dev.py md-diff
python3 -B tools/dev.py md-diff --ci
```

最后一条是阶段验收。日常快速检查使用 16 个种子，每个种子 32 步。两套探针共用启动和通信协议，不共享结果。用 `md-diff --minimize seed-3` 可缩减公开样本的语法或全量投影差异。本机笔记需显式设置 `STRELITZIA_VAULT`，运行 `python3 -B tools/dev.py md-diff --local-vault`。此路径不会从最近工作区推断，CI 也不读取它。抽样上限为 64 份及 32 MiB。每份只打开只读文件句柄，插入和逆操作在独立内存缓冲区执行，结束前逐份复查摘要。

### 大文件试验的边界

自研试用版只扩大本地 Markdown 的富文本分析范围。输入大于 20 MiB、文件大小不超过 100 MiB 时，编辑器保留完整 Rope，解析器按视口投影。参考版沿用原有的源码编辑。超过 100 MiB 的本地 Markdown 由原有分块只读通道接收。图片、SSH、压缩轨迹、电子书和结构化数据不借用此上限。

[检查点扫描](../../crates/violet-markdown-native/src/atlas.rs)保留语法容器边界。段落、围栏和列表不能仅凭固定长度截断。扫描尚未完成时，先显示可信区域，跨区引用保持原文。遇到巨大容器、极密表格、超长行或不确定的上下文，相关区域保留源码。文档变化后，从旧索引往前回退到一个可用入口，再检验新出口与旧后缀。 [窗口投影](../../crates/violet-document/src/windowed.rs) 只对两窗格可见区域及其相邻内容建立语义页。

```sh
python3 -B tools/dev.py md-diff --ci --optimized
python3 -B tools/dev.py md-large
python3 -B tools/dev.py md-build
python3 -B tools/dev.py md-build --verify
```

`md-build` 在当前平台生成一对独立的 Full 试用程序，要求构建输入已提交。输出位于 `dist/0.3-dev/markdown-engine`。Windows 的手动工作流只上传这对试用程序和校验材料，不创建 Release。Linux 可以在 `md-large` 后面追加 `--desktop dist/0.3-dev/markdown-engine/linux-x64/native/violet`，在隔离的 Xvfb 上检验带 BOM 和 CRLF 的 100 MiB 临时试样。这个步骤需要约 200 MiB 的临时磁盘空间用于原件和原子保存副本。
