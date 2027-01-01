<a id="md-independent"></a>
# 从 6,251 行解析器到 Strelitzia 自研内核

[文档内核导览](../README.md#文档内核) · [源码](../../crates/violet-markdown-native/src/lib.rs) · [四种构建](../engineering/development.md#构建配置) · [独立对照](../performance/markdown-engine.html)

一个解析器的工作可以用一条很短的输入说明。

~~~markdown
**说明。**例如，参见 [[图谱#定义|定义]] 和 `a*b`。
~~~

编辑器既要显示正文，也要知道点在哪几个字节上才能编辑双链。反引号里的星号属于代码。句号后面的两个星号又紧贴汉字。修改显示规则时，如果先往原文里塞一个空格，后面的链接、选择与撤销坐标都会受影响。

## 先把 6,251 说清楚

[锁定的上游包](https://docs.rs/crate/pulldown-cmark/0.13.6)有 32,419 个 Rust 物理行。光是测试就有 17,788 行。下表只拆解 `src` 的 13,840 行。

| 互斥分类 | 行数 |
|---|---:|
| 当前采用的手写逻辑、类型、宏和接口 | 6,251 |
| 实体、标点常量与表项 | 3,595 |
| 当前构建关闭的模块和分支 | 1,199 |
| 其他未生效的条件属性 | 21 |
| 保留模块内的测试 | 871 |
| 注释 | 1,288 |
| 空行 | 615 |

在 `fb1c10f`，自研 crate 的 `src` 有 18 个 Rust 文件、3,872 个物理行。公共接口 crate 另有 855 行。两者都包含测试和注释，计数也没有覆盖文档投影、排版、应用和工具。**不能用 3,872 除以 6,251 推算开发工作量、运行效率或程序大小。**

[计数工具](../../tools/lab/md_inventory.py)先验证压缩包与 Cargo.lock 的 SHA-256，再按固定版本的区间划分生成表和停用分支。复查时从仓库根目录运行以下命令。只有源码分类依赖可选的 Pygments 2.21.0。

~~~sh
PYTHONPATH=tools python3 -B -m lab.md_inventory
python3.14 -B tools/markdown_tables.py
~~~

第二条重建并逐字节核对两份数据。字符实体表 26,597 B，Unicode 标点与符号范围表 2,760 B。见[生成依据、版本和许可](../../crates/violet-markdown-native/tables/README.md)。应用运行时无需 Python。

## 让两个引擎只共享合约

~~~mermaid
flowchart LR
    T["Rope 快照"] -->|md-reference| P["连续输入 / pulldown-cmark"]
    T -->|md-native| N["叶片游标 / 原生块解析"]
    N --> Q["分隔符、括号与局部事件队列"]
    P --> E["MarkdownEvent + UTF-8 范围"]
    Q --> E
    E --> K["文档层 · 中文兼容与块索引"]
    E --> S["导航层 · 语义索引"]
    K --> V["源码、原位编辑、阅读"]
~~~

[参考适配器](../../crates/violet-markdown/src/reference.rs)是唯一导入上游 Markdown 类型的模块。它采用表格、任务列表、删除线、脚注、双链、数学六个选项。自研引擎只依赖公共接口、文本内核、`memchr` 和 `unicase`。两个引擎由 Cargo 特性选择，宿主同时启用两者会编译失败。试验驱动启动两个独立进程，无法在一份可执行文件中悄悄改用参考引擎。

### 从叶片到容器

[扫描器](../../crates/violet-markdown-native/src/source.rs)按 UTF-8 块读取，分别跟踪源码位置、逻辑行和制表符缩进列。记住前一个块末尾的 CR，遇到下一块开头的 LF 时合并。块的结束位置保留原始字节数。单叶片区间借用原文，跨叶片和跨行语法才构造必要的连续片段。

第一版反复从树根定位相邻字节。一次 1 MiB 混排探索中，原型构建中位数为 31.44 ms。加入[相邻两片叶子的游标](../../crates/violet-markdown/src/cursor.rs)后为 18.18 ms。这是两次独立编译的短测，不能把全部差值归功于游标。原始记录 `iterations` 也保留了一组超过 9 ms 的表格慢样本。

[块识别](../../crates/violet-markdown-native/src/block.rs)先区分标题、分隔线、围栏、引用、列表、表格及 HTML 原文。[容器栈](../../crates/violet-markdown-native/src/containers.rs)显式保存需要继续处理的行区间，嵌套到 128 层时保留后续内容的文字。表格只把一行的事件交给消费端。发现可能的定义标记时才增加全局定义收集步骤。

### 行内范围为什么要延后确定

`[` 可能只是字面字符。确定了右括号和目标，才知道内部的强调属于哪一层。[括号解析](../../crates/violet-markdown-native/src/inline/brackets.rs)先记下事件槽和分隔符边界。成功闭合时只匹配同一作用域内的星号、下划线和波浪线。其余内容保留给外层。[代码与数学](../../crates/violet-markdown-native/src/inline/atoms.rs)独占自己的范围。数学分组在前 24 层记录身份，更深处按深度比较。极端输入的行为以明确的边界合约约束。

[CommonMark 的右侧分隔符规则](https://spec.commonmark.org/0.31.2/#right-flanking-delimiter-run)解释了开头的例子。闭合星号左侧是标点，右侧是汉字，普通强调规则可以把它当成文字。Strelitzia 在[共享兼容层](../../crates/violet-document/src/cjk.rs)只处理未被占用、未转义、同一行且同一嵌套层级的双星号。原文仍由 Rope 持有。

## 已经测到的收益和代价

Linux x86-64，Rust 1.100.1，固定逻辑 CPU 2。每组两套独立程序，四组交替先后，每个进程六次热观测。表中为 24 次观测的中位数。计时与堆计量分开执行。核对 `cost.pairs`、`cost.heap` 和 `summary`，见[完整记录](../measurements/2027-01-01-markdown-engine.json)。

| 指标 | Reference | Native | 自研目标 |
|---|---:|---:|---:|
| 1 MiB 纯文字解析 | 1.000 ms | 0.789 ms | 0.8 ms |
| 1 MiB 纯文字构建 | 2.560 ms | 3.209 ms | — |
| 1 MiB 混排解析 | 6.230 ms | 6.195 ms | 5 ms |
| 1 MiB 混排构建 | 13.499 ms | 14.351 ms | 11 ms |
| 256 KiB 表格构建 | 5.658 ms | 4.724 ms | 4.5 ms |
| 混排纯解析临时堆峰值 | 6.81 MiB | 0.537 MiB | 2 MiB |
| 混排构建堆峰值 | 10.77 MiB | 3.50 MiB | — |
| 混排派生结构保留量 | 2.61 MiB | 2.61 MiB | 3.5 MiB |

混排初始纯解析的时间接近，Native 的临时堆峰值低约 92.1%。文档构建还要建立页、链接和折叠，Native 的中位数反而高约 6.3%。表格的收益更明确，但离挑战目标仍差约 0.22 ms。下一轮先计量每个区域的跨叶片分配、分隔符匹配和页写入，再决定是否值得投入 SIMD。

取消的区别很大。用 10 MiB 混排在开始后 0.25、1、2 ms 分别请求取消，参考版从预计停止点到返回用时 50.745、48.745、45.759 ms，自研版为 0.016、0.219、0.226 ms。这里包含察觉停止和清理临时对象的时间。仅三个位置，不代表最坏情况。未命中的长分隔符、异常密集结构和多线程竞争仍需要单独检查。

| Full 裸程序 | Reference | Native | Native 增量 |
|---|---:|---:|---:|
| Linux x64 | 50,716,288 B | 50,992,064 B | +269.31 KiB |
| Windows x64 | 42,619,904 B | 42,618,880 B | −1 KiB |

Linux 参考试用版相对冻结基线增加约 0.21 MiB，自研试用版增加约 0.47 MiB。Windows 的 1 KiB 差异很小，不作为选型理由。程序大小与运行时驻留分别评估。

~~~sh
python3 -B tools/dev.py md-report --measure --cpu 2
python3 -B tools/dev.py md-diff --ci --optimized
cargo tree --locked -p violet-app --no-default-features --features full,md-native --edges normal
~~~

**决定**　保留独立原型。参考引擎继续作为默认路径。重新评估需要同时看到代表性工作负载上的构建时间、持续使用成本和更多长尾输入证据。[下一章说明两套引擎如何证明行为一致](markdown-validation.md)。
