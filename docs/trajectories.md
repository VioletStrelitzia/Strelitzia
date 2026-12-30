# 阅读和编辑 Agent 轨迹

适用于 Strelitzia Full 和装有[官方轨迹模块](modules.md)的 Lite。建议对副本操作。普通数据表和 JSON 树不需要安装轨迹模块。

把一个或多个文件拖进 Strelitzia，也可以从文件树打开。识别成功时，左边是按原文顺序排列的事件，右边显示选中消息的正文。窄分屏时事件列表在正文上方。示例全部为合成数据。

- [带工具调用的 ATIF 示例](traces/trajectory.json)
- [Codex 格式的 JSONL 示例](traces/rollout.jsonl)

[调用与结果](traces/tools.png) · [多行编辑](traces/edit.png) · [左右联动](traces/split.png) · [选择 schema](traces/schemas.png) · [Codex 轨迹](traces/rollout.png)

## 各客户端的打开方式

先复制需要分析的会话，尤其是可能仍在追加的日志。普通文件上按 `Ctrl+S` 会把修改保存到当前路径。下表中的文件名是格式示例，Strelitzia 不会主动搜索客户端目录。

| 客户端 | 可拖入的文件 | 阅读时如何组织 |
| --- | --- | --- |
| Codex | `rollout-….jsonl`，或该文件的 `.zst` 归档 | 消息正文与工具调用来自 response_item。event_msg 和上下文记录单列，避免重复计算轮次 |
| Claude Code | 主会话和子任务的 `.jsonl` | 拆分消息中的文本、推理、调用和结果。工具失败仍能跳回调用 |
| DSH | `*.v4.jsonl.zstd` 或解压后的 JSONL | 根据来源区分用户输入和注入上下文。以单独的 tool/call 记录计数，避免重算助手消息中重复的调用 |
| AGY / Antigravity | `transcript_full.jsonl` | 展示用户输入、助手文本、工具参数、系统提示和错误。没有调用 ID 的 GENERIC 记录保留原顺序，不推测配对 |
| Kimi Code | `wire.jsonl` | 区分提示、子任务、上下文副本和循环事件。按 toolCallId 关联工具调用与结果 |
| ZCode | 含 model_io 的 JSONL，或按下文导出的会话 | 对模型请求只取末尾连续的用户消息和工具结果，再展示本次响应。可避免重复展示整段历史，重试仍按原顺序保留 |

如果 Claude Code 备份是整个目录的 `.tar.gz`，先在归档工具中打开 `projects`，只把需要的主会话 `.jsonl` 或 `subagents` 内的子任务 `.jsonl` 复制到临时文件夹，再拖到 Strelitzia。无需还原备份里的配置。编辑和保存只会改变这份工作副本。

本地 `.jsonl.zst`、`.jsonl.zstd`、`.ndjson.zst` 和 `.ndjson.zstd` 文件按需解压。Windows 版内置解压器，Linux 版调用 `/usr/bin/zstd`。压缩文件及解压结果各限 256 MiB，解压窗口限 64 MiB。保存时选择新的 JSONL 或 NDJSON 路径。重开归档仍可看到原始记录。与其他本地文档相同，编辑后可能在 Violet 状态目录留下明文恢复稿。

### 从 ZCode 导出会话

若只有 ZCode 的 SQLite 会话库，先准备客户端正常关闭、变更已经写回主库的数据库副本。不要只复制一个仍有未合并日志的主文件。运行下面的命令时，第二个参数应指向尚不存在的目录。

~~~sh
python3 tools/export-zcode.py /path/to/copy/db.sqlite /path/to/new-folder
~~~

[导出程序](../tools/export-zcode.py)以只读方式访问快照，按原有的消息顺序和组成部分顺序，每个未删除的非空会话输出一个 `session-0001.jsonl` 形式的文件。只带出角色、创建时间和组成部分，用中性编号代替标题。文本和工具参数仍可能包含私人信息。导出结果是可编辑的副本，不会同步回客户端。若模型请求日志与会话导出同时存在，二者可能覆盖同一段活动。

## 阅读

| 操作 | 方法 |
| --- | --- |
| 选中事件 | 单击列表，或按上下方向键、Tab、Shift+Tab。Home 和 End 到达列表两端 |
| 只看部分记录 | 点击“对话”“工具”或“其他”。“全部”恢复完整顺序 |
| 按轮次折叠 | 点击“轮次”或按 `Ctrl+Shift+[`，每轮只显示首条用户消息。再次按快捷键恢复全部事件 |
| 查看长消息 | 在正文区滚动，或按 PageUp、PageDown |
| 前往对应的调用或结果 | 点击正文上方的关联编号，或按左右方向键、空格 |
| 查消息、工具名、调用 ID | 按 Ctrl+K。输入 #7 可直达第 7 条事件 |
| 在原文件查找 | Ctrl+F 搜索原始文本和转义符，Ctrl+H 切到源码替换 |
| 复制 | Ctrl+C 复制选区，没有选区时复制整条消息。对于 JSON 字符串会去掉外层引号并解码转义符 |
| 定位原始字段 | Ctrl+Enter 或 Ctrl 单击列表项。已有源码分屏时会在该栏选中 |
| 同时看原文 | Ctrl+\ 分屏，Ctrl+E 切换当前栏，Ctrl+Shift+E 切换只读阅读 |
| 换格式 | Ctrl+Shift+T 或点击顶部的路径图标，输入格式名即可筛选。比如输入 `zcode` 可选模型请求或会话导出。也可重新识别或改用普通 JSON 树 |

一条原始记录可以拆成几条事件。例如 ATIF 的一次助手回复可以包含正文、两个工具调用和两个观测结果。列表编号是视图中的顺序，不会写回原文件。轮次按包含用户消息的原始记录计数。只使用非空的调用 ID 配对，多个同 ID 的调用同时等待返回时不猜测。配对按文件顺序进行，不要求返回顺序与调用顺序相同。

工具命令和返回值都作为文本处理。聊天消息仅在当前选中时解析简短的 Markdown。阅读不会执行命令、访问工具服务或加载消息引用的图片。事件搜索使用内存快照，在后台执行。结果存储事件序号，只为可见项生成标签。超过 256 KiB 的事件按预览、工具名、调用 ID 及原文分段查找。此时消息深处的 JSON 转义按原始拼写匹配。

## 组合筛选与轨迹对照

在 `Ctrl+K` 中输入 `role:assistant turn:2-6 error:no`，按 `Enter` 定位单条，按 `Ctrl+Enter` 将全部匹配留在左侧列表。`role:call,result tool:search pair:yes` 可查看名称包含 search 且已配对的工具记录。`role` 还可为 `user`、`system`、`reasoning`、`error` 或 `event`。空格分隔的其他文本作为一个检索短语。`#100` 直接前往原始第 100 个事件。清除筛选用“全部”。

- 打开两份轨迹，按 `Ctrl+Shift+K` 将当前文件与最近一份其他轨迹对照。按轮次、角色和同角色内的次序对齐，按 `Enter` 查看差异位置。记录新增或缺失可能造成后续错位。不同文件里的同名调用 ID 不作为跨文件主键。
- `Ctrl+Alt+K` 在新标签中显示角色计数、调用与返回编号、可计算的间隔和文件中明确给出的 usage。最多列出前 1,024 次调用。仅对可解释的时间戳计算间隔。累计 token 快照只取最后一条，独立 usage 记录的加总单列显示，重复快照可能重复计数。超过 256 KiB 的单条记录跳过 usage 分析。
- 命令 `trace-redact` 生成新的 JSONL 缓冲区，只输出角色、轮次、记录编号、配对位置和固定占位正文。原始正文、名称、参数、路径、时间和未知字段都不写进这份结构副本。手动检查后另存。原始轨迹的普通字段编辑仍然保留未知字段。


## 编辑

右键消息或列表项可复制、查看源码、编辑消息。也可选中后按 Enter、F2 或双击。消息编辑器支持多行粘贴、输入法、选择、复制和撤销。Enter 换行，Ctrl+Enter 应用到当前文档。修改后按 Esc 可以继续编辑、应用或放弃此次输入。Ctrl+S 应用并保存。应用后可以按 Ctrl+Z 撤销整个字段修改。

- JSON 字符串按解码后的内容编辑。双引号、反斜杠、换行会自动转义，JSONL 中一条记录仍只占一个物理行。
- 对象或数组用原始 JSON 语法编辑。替换值必须是同类容器，JSONL 的容器仍要写成单行。
- 未映射的事件会保留原始记录供查看，复杂结构改动直接在源码里完成。修改字段前重新核对文档身份、版本和当前索引。其他字段、未知元数据、重复键、BOM、原有行尾和缩进沿用原文。
- 超长事件显示开头和原始字段大小，点击“查看源码”可定位完整字段。原始字段和编辑后的编码均限制为 256 KiB，超出时直接在源码中编辑。单条编辑框中尚未应用的输入不会成为已保存文件。涉及重要实验记录时，请使用“另存为”保留原始版本。
- JSONL 字符串修改会先尝试局部更新，即使同一行还有其他事件。先验证整个记录的角色、字段位置、关联 ID、名称和时间，再调整后续偏移。结构发生变化时完整重建。切到源码或打开分屏时，内容未变的 JSONL 轨迹沿用事件索引，仅对可见文本着色。

## 按 schema 挂载

[内置规则](../assets/trajectories.toml)与自定义规则使用相同的字段映射。支持 ATIF 的 steps、Codex 的 response_item、Claude Code 的消息块、OpenAI 风格的 messages 和 Responses、常见 role/content 数组和逐行记录、ShareGPT 的 conversations。不同版本可能具有额外字段。规则只投影所选字段，源码始终可用。

**[同一文件混用多种记录](traces/mixed.png)**

每份文件使用一套 schema，规则可以按记录类型选取不同的字段。[混合格式示例](traces/mixed.runlog)把自定义日志、Codex 工具调用、Claude Code 消息、聊天记录及 ATIF 步骤放在一个 JSONL 文件里。把[混合映射](traces/mixed.toml)合并到用户设置后，重新启动即可拖入 `.runlog`。已有 `[formats]` 表时只追加其中的 `runlog` 行，并把 `[trajectories.mixed]` 及其组成部分完整放到配置末尾。

默认从文件开头至多 16 KiB 中匹配字段名和角色值。若第一行很长，还会查看这行末尾约 4 KiB，以识别把类型标记放在末尾的请求日志。自定义规则优先于内置规则，组内 priority 高的优先，同分按规则名排序。同名自定义规则可以覆盖内置项。用户设置中的映射重启后生效，窗口里手动选择的格式只对当前加载的文档有效。

假设每行的记录是这样的。

~~~json
{"actor":"owner","at":"09:10","data":{"text":"列出已完成的任务。"}}
{"actor":"bot","at":"09:11","data":{"text":"已完成两项。"}}
~~~

在用户的 settings.toml 中增加下面的条目。已有 formats 表时只在表中加一行 audit。Strelitzia 不会从被打开的目录加载配置。

~~~toml
[formats]
audit = { template = "jsonl", schema = "bench", view = "data" }

[trajectories.bench]
title = "Team log"
match_keys = ["actor", "data"]
match_field = "actor"
match_values = ["owner", "bot"]
records = ["$"]
role = ["actor"]
time = ["at"]
aliases = { owner = "user", bot = "assistant" }

[[trajectories.bench.parts]]
path = "$"
body = ["data.text"]

[[trajectories.bench.parts]]
path = "data.calls"
kind = "call"
name = ["name"]
link = ["id"]
body = ["arguments", "input", "$"]

[[trajectories.bench.parts]]
path = "data.results"
kind = "result"
link = ["call_id"]
body = ["output", "text", "$"]
~~~

| 字段 | 解释 |
| --- | --- |
| template | 文件外层编码。支持 json、jsonl、ndjson、jsonc 等内置模板 |
| schema | 对应规则名。auto 自动探测，json 强制使用普通树 |
| view | data 打开阅读视图，source 先看源码。显式行号和已恢复的窗口位置优先 |
| match_keys | 自动识别时必须同时出现的字段名。留空时只能手动选择或按后缀指定 |
| match_field、match_values | 指定判别字段和可选值。判别时比较字符串值 |
| priority | 同一组规则都匹配时优先使用数值较大的规则，默认 0，可选范围 −128 至 127 |
| records | 记录容器的候选路径。$ 指当前顶层值。数组逐项读取，JSONL 每行从根开始 |
| role、name、link、time | 按给定顺序读取角色、工具名、配对 ID 和时间。点号表示嵌套字段 |
| aliases | 将自定义角色映射到 user、assistant、system、reasoning、call、result、error 或 event |
| parts | 每条记录的组成部分。path 指向一个值或数组，body 按优先顺序选正文，可覆盖 role、name、link |
| kind | 固定该组成部分的角色。比动态角色优先 |
| when、values | 可选条件，按记录上的某个字段筛选适用的组成部分 |
| stop | 此项已生成事件时，跳过后续规则。适合互斥的多种消息字段 |
| tail_roles | 只保留数组末尾角色在名单内的连续项。需要动态 role 字段。如 `["user", "result", "error"]` |
| skip_empty | 为 true 时跳过空字符串，适合响应里的可选正文 |

路径只支持字段和根标记，不支持脚本、网络查询、正则表达式或任意 JSONPath。每条路径最多 8 层。最多 32 个自定义 schema，每个最多 24 个组成部分。文件扩展名、键名与显式规则的例子见[设置模板](settings.example.toml)。

## 大文件与回退

本地未压缩文件超过 100 MiB 时先读第一块，首块匹配轨迹规则或设置中明确指定了轨迹模板时，可完整加载至 256 MiB。更大的未压缩文件继续分块只读。首块不足以自动识别时，可以给相应扩展名设置显式 schema。普通 JSON 的分析上限仍为 20 MiB，远程文件的编辑上限为 100 MiB。

轨迹最多 131,072 条事件。逐行记录、根数组和首选的顶层命名数组按记录解析。更深的容器路径会保留临时语法树，单次最多 131,072 个节点，深度上限 64。损坏的数据、超出上限的记录可用源码查看。

启动时只指定一个本地文件，Strelitzia 会在创建窗口时并行读取。大型本地 JSONL 在完成读取前就能呈现首批只读摘要。流式索引会与读取并行，正式列表以完整校验和合并的结果为准。部分可局部更新的文本编辑使用 256 条事件一页的偏移表，必要时重建。若有恢复稿，则按恢复的文本重新识别。指定源码视图、带行号打开、批量加载或恢复已有标签时，不会提前构建整条时间线。

在至少有 6 个可用逻辑处理器的机器上，大型 JSONL 可以分成最多四段处理。除达到 8 MiB 的文件外，至少 1 MiB 且有 4,096 行以上的密集记录也可以使用此路径。分段只取真正的换行符，不能把消息内的 Unicode 行分隔符当成记录边界。一次只分段处理一份文件，按原文顺序合并后再关联调用。遇到尚未收到结果的重复调用 ID 时，不猜测对应关系。收到结果后会归还该 ID 占用的配对预算，后面的不同调用仍可正常配对。

[字段解析与配对](../crates/violet-document/src/data/trajectory.rs) · [应用层与筛选](../crates/violet-app/src/trajectory.rs) · [原生列表和消息编辑器](../crates/violet-app/src/ui/trace.rs)

## 在本地复查识别结果

在项目目录运行[检查程序](../crates/violet-app/examples/trace_audit.rs)，参数使用 JSONL 副本，也可使用上述压缩后缀。它只用内置规则，在内存里替换一个字符串，核对事件位置、配对、未编辑部分以及局部更新和完整重建的结果。程序不会写入输入文件或打印消息正文。

~~~sh
sh tools/cargo-local run --release --locked --offline -p violet-app --example trace_audit -- docs/traces/rollout.jsonl
~~~

`records` 是原始记录数，`events` 是拆分后的事件数。`calls` 和 `pairs` 分别表示调用次数和成功配对数。`verified=1` 表示该次内存编辑通过校验。`no_edit=1` 表示没有适合这个检查的字符串字段。`load_us`、`index_us` 和 `edit_us` 分别是读取、建索引和修改后更新索引的微秒数，窗口绘制与磁盘写回单独测量。
