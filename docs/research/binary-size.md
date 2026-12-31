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
