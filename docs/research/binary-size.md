# 48 MiB 里装下了一座工作站

<a id="layout-binary"></a>
[体积与验证](../../README.md#体积与验证) · [原始发行说明](../../DISTRIBUTION.md) · [本地构建记录](../measurements/2026-12-31-reading-research.json)

先问文件里装了什么，再问使用时读进来了多少。下载体积、解压体积、程序映射、页面缓存和 PSS 是五种不同的成本。

## ELF 的切面

Linux Full x64 的四个文件都去除了分离的调试链接。使用 `readelf -SW` 或 `size -A` 读取节长度。只读数据包含字体和静态语法表，文件字节不等于它们在启动时的驻留量。

| 版本 | .text | .rodata | 整个文件 | 摘要前八位 |
|---|---:|---:|---:|---|
| 0.2.7 r2 | 25.98 MiB | 16.44 MiB | 48.70 MiB | `37020911` |
| 0.2.7 本地试用 | 26.15 MiB | 15.45 MiB | 47.90 MiB | `a2f9460a` |
| 工作站重构 `8534af2` | 26.35 MiB | 15.45 MiB | 48.15 MiB | `50e8c29e` |
| [开发构建 `f15a513`](../measurements/2026-12-31-iteration.json) | 26.33 MiB | 15.45 MiB | 48.13 MiB | `befcbb9d` |

从 r2 到第一份试用版，整文件节省 832,992 B。`8534af2` 相对试用版增加 258,880 B，其中可执行代码增加 211,200 B，只读数据增加 64 B。后续 `f15a513` 回收了其中的 25,088 B，仍比试用版大 233,792 B，比 r2 小 599,200 B。对照包含多项修改，不能把差值全归因于某个函数。可核对[原试用版的大小与摘要](../measurements/2026-12-31-linux-try.json)。

## 把语法表留在只读区

Tree-sitter 的稠密状态需要高速访问。构建器把重复值块转换成索引，共享稀疏状态中的有序符号列表。只有一个符号时直接编码。读取时定位所需的块，打开第一份代码文件时无需解压完整语法。

9 套语法的稀疏数据由 1,978,762 B 变为 937,788 B。这是[表数据对照](../measurements/2026-12-31-quick-io.json)的结果。反向看，新增查表指令、对齐空隙和异常信息都会抵消净收益。若它们改变了错误恢复或前瞻枚举，节省再多也不能采用。

~~~sh
python3 -B tools/test-tables.py
python3 -B tools/test-parsers.py
readelf -SW "$VIOLET_BINARY"
~~~

前两项需要准备锁文件对应的 Cargo 源包。第二项属于语法变更专项。常规的 `cargo build` 不自动安装桌面补丁，实际打包路径见[构建说明](../engineering/development.md)。

## 代码最密集的地方

[Chromium 的 orderfile](https://chromium.googlesource.com/chromium/src/+/refs/heads/main/docs/orderfile.md)和 [Propeller](https://research.google/pubs/propeller-a-profile-guided-relinking-optimizer-for-warehouse-scale-applications/)都利用实际访问顺序改善局部性。桌面应用需要分别观察空窗、Markdown 与 PDF 的触达页。为一个样本调整代码布局可能增加另一个样本的缺页。

正式排序必须和训练程序、生成依赖及锁文件对应。首轮保留 packed 路径，不在每次修改后重新训练。中文字体继续完整内嵌，保留后台异常隔离。若目标转向 45 MiB，先用匹配的符号文件定位实际的代码贡献，再比较依赖裁剪和冷路径体积。

<a id="kernel-footprint"></a>
## 收拢被反复编译的循环

用 [ca57627](https://github.com/VioletStrelitzia/Strelitzia/tree/ca576274005e5575ab4048a6d058a621e851f57e) 的 Linux Full 为对照。第一轮替换引用标签、字素和日期格式化后，程序反而增加约 37 KiB。去掉一个直接依赖不保证主程序变小，图形库可能仍在用它，泛型展开和链接布局也会改变净结果。

用 `nm -SC` 对同一构建分离出的符号文件按起始地址去重。只数表内各入口大于等于 500 B 的函数体，排除较小的转发函数。内联与寄存器分配会改变归属，不能把各行相加当作完整体积收益。

| 入口 | 原实例数 | 现实例数 | 处理边界 |
|---|---:|---:|---|
| 工作区遍历 | 7 | 1 | 只向查找、搜索和目录缓存传递文件回调 |
| SFTP 目录读取 | 9 | 1 | 按批交付，不复制底层读取循环 |
| 大文档视口组装 | 5 | 1 | 借用取消检查 |
| Tree-sitter 文档构建 | 5 | 1 | 解析、局部查询和折叠合并共享入口 |
| Tokio 单线程运行循环 | 22 | 1 | 在栈上保留不同的请求与结果，共用等待入口 |

[传输入口](../../crates/violet-workspace/src/sftp/native.rs)将具体请求固定在调用者的栈上，运行循环只接收借用的 future。没有新增堆装箱、线程或常驻进程。每个请求的取消、超时和出错清理仍处于原来的运行时作用域。测试覆盖借用返回值、非 Send 数据、未启动即取消、传输错误、超时析构和后续请求。另用本机 OpenSSH 的 `sftp-server` 子进程验证临时文件的列表、读写、冲突和局部浏览，不涉及外部登录。

| ELF 文件 | 原生基线 | 专用内核与共享入口 |
|---|---:|---:|
| 代码段 | 27,909,137 B | 27,380,817 B |
| 只读段 | 16,211,216 B | 16,218,384 B |
| 应用程序 | 50,754,208 B | 50,115,232 B |

两份最终文件均移除了 `.gnu_debuglink`。净减 638,976 B，即 624 KiB。即使符号数变少，也要单独验证运行时间、缓存与取消。未测量本轮 Windows 优化发行文件大小。[分阶段证据与对照条件](../measurements/2027-01-02-text-kernel.json)

<a id="sheet-serial"></a>
## 一列日期需要一个完整的历法库吗

XLSX 在这条路径上只有日期、时刻、两者组合和保留原值四种输出。[Excel 两种日期系统](https://support.microsoft.com/en-us/office/date-systems-in-excel-e7fe7167-48a9-4b96-bb53-5612a800b487) 相差 1,462 天。默认系统还保留 [1900 年虚构的闰日](https://learn.microsoft.com/en-us/troubleshoot/microsoft-365-apps/excel/wrongly-assumes-1900-is-leap-year)。这两个差异都不能通过本机时区修正。

[专用显示模块](../../crates/violet-document/src/sheets/office/serial.rs)按 400 年、100 年、4 年和单年拆解序号。日期和时间一次写入 19 字节栈缓冲，网格立即消费。未知格式、无效数字和超出可显示年份的日期保留原值。小数日仍按原规则四舍五入到秒。轨迹时间戳、带偏移量的时间和通用历法继续使用 Jiff。

对 0 至 2,958,465 的整数序号，分别按两套日期系统与原先的 Jiff 路径核对，共 5,916,932 组。另有小数日及特殊值测试。2,048 行、四列、共 8,192 格的合成工作表，从已经打开的工作簿读入一张表，含 XML 解析、构建网格、建立索引和释放，耗时中位数从 3.939 ms 降到 3.044 ms。分配从 28,866 次降到 8,386 次，堆请求峰值仍在 170 KiB 左右。输出摘要一致。没有测试任意 Excel 自定义格式的完整兼容性。
