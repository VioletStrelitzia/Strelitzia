# 构建空间与历史资产

> 0.2.7 使用 MITNC-1.1。选择 0.1.0 至 0.2.4 的历史发行物时，文件名中含 `-MITNC-1.1-` 的包使用新许可，原标签与原包保留原许可。详见[发行说明](../DISTRIBUTION.md)。

> 公开下载校验请用 [GitHub Release](https://github.com/VioletStrelitzia/Strelitzia/releases/latest) 页面随附的 SHA-256 清单。下文保留开发阶段原始包的核对步骤与记录，公开安装包及压缩包已补入许可证。

## 日常使用

运行 Strelitzia 只需下载对应平台和版本的安装包或压缩包。`target/` 包含开发环境、Rust 中间文件和实验数据，分发时无需复制。安装 Lite 也只需复制所选的 `.vmod`。Linux 的 `dist/violet` 与版本化程序在同一文件系统上可共用一个 inode，核算时只计一次。

本项目的 `target/` 中还装有本机工具链和历史实验。请保留 `target/toolchains`、`target/cargo-home`、`target/native` 和 `target/archives`。对这个目录做无范围限制的清理会连这些内容一起移除。

## 0.2.7 r2 发行文件

`Strelitzia-0.2.7-r2-source.tar.gz` 包含工作区实际源码、锁文件、界面与品牌资源、桌面补丁、构建配置和说明文档。程序、十份语言模块与合集、四份原生模块、中英文样书、Excel 和 PDF 示例、平台清单与品牌包均列入总校验清单。Linux 两版使用 `packed` 链接。此次未采集性能数据或训练新的启动排序。

核对完整的 0.2.7 r2 发行目录时，在 r2 源码包的根目录使用 `python3 -B tools/verify-release.py dist`。脚本会从当前源码读取版本号。只下载了个别文件时，按[发行说明](../DISTRIBUTION.md#download-verification)核对校验清单。保留的 0.2.1 至 0.2.6 可在 `dist` 下分别核对各自的总清单，例如 `sha256sum -c Strelitzia-0.2.3-SHA256SUMS.txt`。历史 0.2.0 基线使用 `python3 -B tools/verify-release.py --baseline dist`。同名源码档案不会被快照工具覆盖。

组装同类发行目录时，在配对的 Linux 与 Windows 包就绪后，先执行 `python3 -B tools/brand-kit.py --out dist`，再运行 `python3 -B tools/source-snapshot.py --out dist --include dist/Strelitzia-0.2.7-r2-brand.zip`。快照工具会自动生成语言合集。公开单个模块、样书、工作簿、示例 PDF、许可和验证记录时，把对应的版本化文件放在发行目录，分别用 `--include` 添加。品牌包包括可编辑图稿、图标、主题定义与中英文窗口截图。重建 Windows 程序时，`tools/reproduce.py` 从已校验的 ZIP 内取得预期程序摘要。只有下方的历史版本使用训练数据和测量报告。

## 查看与清理

以下命令均在 Linux 的源码根目录运行。先看哪些空间可以回收。可运行 `python3 -B tools/test-storage.py` 在临时小项目中验证硬链接计量、锁、活动句柄、草稿、缓存白名单和归档恢复。

~~~sh
du -sh target dist
python3 -B tools/storage.py --overview
python3 -B tools/storage.py
python3 -B tools/storage.py --test-caches
python3 -B tools/storage.py --desktop-caches
python3 -B tools/archive-bench.py
python3 -B tools/archive-bench.py --tab-notes
node benchmarks/fixtures.test.mjs
~~~

- `--overview` 按分配的磁盘块统计整个项目，只读目录元数据，不跟随符号链接。跨目录硬链接只计一次，优先记入发行物、受保护的工具或归档。`allocated_bytes` 是总量，不能全部当成可回收量。仅覆盖当前文件系统，跳过的目录项计入 `unavailable_or_foreign_entries`。编译或测试正在写入时目录会变化，请在空闲时核对。
- 如需限制项目体积，可指定预算。例如 `python3 -B tools/storage.py --overview --max-gib 10` 会检查 10 GiB 的预算。超过预算或出现未计入项时返回非零退出码，只提醒，不会执行清理。该开关不能与删除操作组合。
- [storage.py](../tools/storage.py) 默认列出 `target/debug` 与 `target/release` 的 `build`、`deps`、`.fingerprint`、`incremental`，分开核算还有其他硬链接的文件。加 `--prune-cargo` 才清理这四种目录。执行前检查 Cargo 锁、活动引用、文件类型、所有者和路径。顶层程序、示例、调试符号和其他目标目录保留。下次编译会重建缓存。
- `--test-caches` 只列出已经完成的 Weston 测量私有目录。`--prune-test-caches` 清理其中符合目录结构和文件名规则的 Mesa、字体缓存。工具只处理 `target/bench-xxxxxx` 内的测试副本，不访问用户的全局驱动缓存。
- `--desktop-caches` 列出 `target/qa` 下输入法、搜索、模块和长测的私有 Mesa 缓存，显示相对路径和分配字节。`--prune-desktop-caches` 只清理识别出的 `mesa_shader_cache`。检查项目、测试目录、结果标志文件和缓存内容，要求至少一小时未改动，遇到活动进程引用时停止。目录名不匹配、结果缺失、有陌生文件或链接的缓存都会跳过。截图、工作区、恢复稿和用户全局缓存不在清理范围内。
- [archive-bench.py](../tools/archive-bench.py) 检查旧 Weston 测试目录中的 10 MiB 固定样本和 Callgrind 原始分析文件。加 `--apply` 才开始归档。预览会跳过训练目录中的多重硬链接、符号链接、带扩展属性的文件和其他不符合规则的条目。工具重新读取压缩档并逐项验证内容、权限与大小，确认没有活动引用、待处理文件没有变化后才移除散件。测量 JSON、`startup.order` 和 `startup.pages` 留在原目录。新归档和索引合计超过原件时保留原件。需要 GNU tar 和 Zstandard。
- `--tab-notes` 单独检查已结束至少一小时的旧桌面标签实验。只接受 `target/qa/tabs-xxxxxx/notes` 中能按原模板逐字节重建的 6,000、12,000、24,000 或 36,000 段测试笔记。必须有本轮结果文件。符号链接、多重硬链接、有扩展属性、改过内容的笔记都会跳过。与其他归档一样，加 `--apply` 才实际执行。
- `sh tools/smoke tabs` 完成后核对还原的笔记内容并移除合成输入。`sh tools/smoke reuse` 成功后移除两组像素一致的临时截图，保留每帧 RGB 摘要、文档和测试结果。两者都只处理当前新建目录中登记的生成文件。校验未通过时保留现场，设置 `VIOLET_EPHEMERAL_FIXTURES=0` 可以保留完整样本。
- `sh tools/smoke trajectory` 和 `authoring` 通过 Lite 测试时，退出测试窗口后由同一程序卸载该用例在独立状态目录里安装的轨迹模块。保留失败现场，`VIOLET_EPHEMERAL_FIXTURES=0` 可保留已通过用例的模块副本。
- `sh tools/wayland` 按需生成输入。默认移除成功测量后的大型合成输入，保留报告和复现实验所需的布局文件。若要调试夹具，在运行前设置 `VIOLET_EPHEMERAL_FIXTURES=0`。

## 0.2.0 升级时的清理记录

下列数字按文件系统分配的块统计。Cargo 中仍被外部硬链接保留的部分不算回收。归档项已扣除压缩文件与索引的占用。共净回收 **47.01 GiB** 原有文件空间，参见[清理核对单](measurements/2026-12-29-storage-0.2.0.json)。这不代表整个分区的可用空间必然增加同样的数值。

| 原有文件类型 | 处理方法 | 净回收 |
| --- | --- | ---: |
| 本地 debug 和 release 编译中间文件 | 仅限 Cargo 可再生成部分 | 35.37 GiB |
| 已结束的 Weston 测试私有缓存 | 2,024 个驱动与字体缓存目录 | 0.92 GiB |
| 已结束的 Xvfb 测试私有缓存 | 41 个 Mesa 目录 | 0.09 GiB |
| 合成大文件与 Callgrind 记录 | 569 份归档 | 4.46 GiB |
| 早期实验程序及其符号 | 121 份归档 | 4.62 GiB |
| 旧合成文档 | 865 份归档 | 0.65 GiB |
| 早期标签测试中可逐字节还原的笔记 | 另外 13 组、156 份归档 | 0.21 GiB |
| 旧版框架展开目录 | 14,967 个文件归档 | 0.69 GiB |

归档写完后重新流式读取，逐项核对摘要、长度和权限。五个压缩档还分别抽取一个成员到独立位置恢复验证。原目录只移除经过复核、内容没有变化的散件。旧发行程序、直接引用的测量结果、0.1.2 基线、工具链与 Cargo 源包继续保留。本轮临时构建和解包过程的产生量与清理量另列，不加入表内合计。清理第一批 Xvfb 缓存时还核对了 151 个测试结果标志文件的摘要，其中新增测试所占的 73.86 MiB 缓存已单列。

另外，首次 0.2.0 Linux 测试包、源码快照及调试对已合并到 `target/archives/first-package-0.2.0/`。归档前占 265.78 MiB，归档后约 80.67 MiB。18 个成员的字节与权限已复核。索引中的 `links` 标出 13 个可由同一文件的其他名字还原的测试链接。对应的 Windows 文件保留在 `dist` 中。加入后台字形准备之前的程序、调试符号和改动所涉及的源文件，另存于 `target/archives/reference-0.2.0/`，从 251.70 MiB 压至约 64.73 MiB。引入后台字形准备后的候选包（Full `b271b6db`）另归档在 `target/archives/glyph-reference-0.2.0/`。共核对 27 个成员与 50 个别名，285.09 MiB 压至 83.82 MiB。对应的[测量记录](performance-glyph-candidate.md)可独立查看。这些属于本轮工作区，不计入此前文件的回收量。

另有本轮产生的 21 个固定内容大文本与 20 份 Callgrind 记录，已在写入归档并核对后从 277 MiB 压至 2.95 MiB。两类各抽取一份验证恢复，实验目录中的 90 个其他文件摘要没有改变。使用多个硬链接保留的训练记录继续留在原处。

清理三轮构建的源码副本前，将 1,251 个相同成员与保留的源包逐项核对，剩余 1,846 个实验差异及生成依赖另外归档。监听优化的实验程序、符号和临时依赖共 926 项，也已验证并单独归档。原始时间序列、报告和复现排序不随临时编译目录清理。另核对本轮十组隔离测试中的 115 份轨迹模块副本，均匹配已记录的四份程序摘要。归档后从 50.76 MiB 降到 304 KiB，同时复查了这些临时目录内其余 515 份文件的摘要。

Windows 交叉构建会先在目标目录准备补丁依赖，Cargo 可能因此没有建立 `CACHEDIR.TAG`。本轮遇到这种情况时，整目录清理没有执行。只检查本次新建的主机和 Windows 目标各自的 `release/build` 目录，核对 635 个构建单元、包名、文件身份和锁后回收约 1.81 GiB。未加入清理的 719 个文件均在操作后重新核对。不要手工给已有目录加标记来启用整目录删除。

更新文件监听前的双平台候选版本保存在 `target/archives/notification-reference-0.2.0/`。核对 49 个成员、17 个别名后，从 333.67 MiB 压至 143.29 MiB。另有 3,096 个临时源码、依赖与程序副本，经保留的源档和 ZIP 逐项验证后回收，净节省 215.82 MiB。

本轮还将 226 张重复的早期测试截图和 14 份可按模板重建的合成文本合并归档，从 64.01 MiB 压至 2.82 MiB。保留了 43 张逐字节一致的可直接查看的截图，没有选择最终发行测试和有引用的目录。再次复测的 23 个模块安装用例均能在成功后回收自己的临时安装。清理末轮 8 处测试专用缓存后，另行核对了 20 个结果文件。上述临时目录都在本轮产生，不重复加入 47.01 GiB。

### 本机的 Windows 交叉编译工具

`target/archives/Windows-cross-0.2.0` 是本机私有备份，不随源码或发行包分发。它保留交叉编译器、目标标准库、着色器与 MinGit 夹具等，另有 1,335 项 Cargo 仓库缓存文件摘要。恢复依赖本机的 `target/cargo-home` 和 `target/toolchains`。已有归档约 184 MiB，每次恢复会新建约 1.7 GiB 的临时目录。需要使用时在项目根目录运行以下命令。

~~~sh
(cd target/archives/Windows-cross-0.2.0 && sha256sum -c SHA256SUMS)
python3 -B target/archives/Windows-cross-0.2.0/restore.py
~~~

恢复脚本会在新目录核对本机缓存、执行离线 fetch，并重新编译独立 Windows 探针。已验证探针与发行探针仅有 PE 头的时间和相应校验字段不同。实际发布包的验证仍以完整 SHA-256 为准。用打印出的目录代替下方的 `RESTORED`。

~~~sh
sh RESTORED/env.sh python3 -B tools/windows/build.py --target x86_64-pc-windows-gnu --edition full --offline --tests --package --out RESTORED/dist
~~~

## 恢复本机旧实验

`target/archives/` 内的每个 `verified-*` 目录均有 `index.json` 和 `inputs.tar.zst`。索引记录压缩档 SHA-256，以及每个成员在项目内的相对路径、大小、权限和摘要。实验程序归档可能包含本机构建路径和调试符号，仅供本地复核。

先从索引核对压缩档摘要和成员路径。以下示例从一个已核验的本地归档恢复单个文件到独立位置，`archive` 与 `member` 用实际索引值替换。

~~~sh
archive=target/archives/verified-XXXXXXXX
member=target/bench-XXXXXX/TenMiB.txt
sha256sum "$archive/inputs.tar.zst"
dest=$(mktemp -d)
tar --zstd -xkf "$archive/inputs.tar.zst" -C "$dest" -- "$member"
sha256sum "$dest/$member"
~~~

需要回到原路径时，先核对成员，再用 `-C .` 代替独立目录。`-k` 会阻止覆盖现有文件。历史归档也占用磁盘，请保留其索引和压缩档。恢复稿与性能试验档分开保存，详见[文件边界](../MANUAL.zh-CN.md#文件边界)。

## 在新目录复现发布程序

普通构建会按机器的临时路径建立补丁缓存。Cargo 可以在编译时使用这些目录标识，改变目录名也可能改变生成的程序和 Lite 模块摘要。用于比对发行版的[复现工具](../tools/reproduce.py)会在空目录生成一份新的源码副本，核对原始依赖锁和补丁依赖树，再按[发行清单中的相对路径](../tools/release-layout.json)整理副本。硬链接只建在本次私有构建目录中。无需保存此前的 Cargo 编译目录或使用相同的个人主目录。

在可信的 0.2.0 源码根目录执行。`dist` 可以是原有发行目录，也可以只包含对应的总摘要清单、`Violet-0.2.0-manifest.json` 和 Linux 的 `Violet-0.2.0-startup.tar.gz`。另需准备记录中的 Rust 工具链、离线 Cargo 源包和平台开发依赖。Windows GNU 交叉构建沿用本机恢复的交叉环境，`RESTORED` 指上文脚本给出的临时目录。

~~~sh
python3 -B tools/test-layout.py
python3 -B tools/reproduce.py linux --reference dist
sh RESTORED/env.sh python3 -B tools/reproduce.py windows --reference dist
~~~

默认依次验证 Full 和 Lite，也可用 `--edition full` 或 `--edition lite`。构建完成后默认回收整个临时目录。若需要另存复现程序，使用 `--out` 指定一个尚不存在的目录。`--scratch` 可指定空间充足且允许执行程序和创建硬链接的现有工作目录。建议依次完成各平台，减少同时占用的编译空间。命令遇到依赖源文件变化、错误的程序摘要或过期的启动排序会中止。

Linux 还会检查启动符号的完整名称、顺序、预读页与代码段摘要。脚本只使用原有训练记录，不需要打开图形窗口。核对对象是最终单文件程序、Windows ZIP 内的 `Violet.exe` 和两平台各两份原始模块。ZIP、tar.xz 和安装包由发行总清单另外校验，不承诺重新打包后的容器字节相同。

维护新版时，在移除依赖展开目录前，可运行 `python3 -B tools/record-layout.py --help`。传入两平台的实际源码根、目标目录和各自最后生效的 `config.toml`，输出到新文件。只有确认两套构建源自同一份 `Cargo.lock` 且包含各自的桌面和语法补丁后，才更新新版本的布局记录。原发行清单用于复核对应版本。

## 独立源码基线

本机 `target/archives/release-0.1.2/` 保存旧程序与匹配的 `violet.debug`，`target/archives/release-0.2.0/full/` 和 `target/archives/release-0.2.0/lite/` 保存新版本调试对。每组目录都可单独核查 `SHA256SUMS`。`target/release/violet` 对应当前 Full，调试对保留静态符号。单文件分发程序已去掉 GNU debug link。核算时同一文件的多个硬链接只计一次。

本机保留的 `dist/baseline-0.1.2/` 含 313 份源文件的归档、六份发行与实验资产、编译工具信息、44 个基准目录的索引和校验清单。`Violet-0.1.2-source.tar.gz` 从归档根展开，建议先新建空目录。这个版本的 Git 提交不足以单独恢复当时的工作区。

0.2.0 使用 [source-snapshot.py](../tools/source-snapshot.py) 收集指定源码目录中的当前文件，包括未跟踪的正式源码和工具。它不包含 Git 元数据、构建树或个人文档目录，并在写出后重新解包核对。`Violet-0.2.0-source.tar.gz` 自带 `Violet-0.2.0` 根目录，`Violet-0.2.0-startup.tar.gz` 另存 Full 与 Lite 各自的启动排序和页清单。不同构建应重新训练，切勿在不同版本、编译器或优化级别之间直接复用排序结果。


### 校验 0.2.0 历史交付物

有完整的本地 `dist` 时可在 0.2.0 源码根目录运行 `python3 -B tools/verify-release.py dist`。脚本只读文件，逐块计算 SHA-256，无需启动安装程序或展开一套完整的应用副本。它检查各平台清单、源码快照每个成员、启动排序记录和两版 Linux 主程序的对应关系，以及 Windows ZIP 内各项和同版验证报告。还会比较 Linux 主程序及模块与实测时的文件摘要、复核 180 项构建、测试和训练输入，从每次测量重算主测与各项对照的统计值，检查交互测试的正反顺序，再计算达标项，检查 50 / 100 标签长测记录中的程序、时长和文件核验结果。清单用于发现传输损坏和混入不同构建的情况，仍需从可信来源取得文件。

生成源码档时须在 Git 工作树内执行 `tools/source-snapshot.py`，并使用一个没有同名源码、启动及总清单的输出目录。生成完整配套档时，先把已经验证的版本化发行物放在该目录，再把两次 `train-linux.py` 输出里 `refined` 指定的目录传给 `--profiles`。例如下方的 `FULL_PROFILE` 和 `LITE_PROFILE` 都是 `target/bench-xxxxxx` 路径。归档脚本不会覆盖旧清单。

~~~sh
python3 -B tools/source-snapshot.py --out dist --profiles "$FULL_PROFILE" "$LITE_PROFILE"
python3 -B tools/verify-release.py dist
~~~

要验证能否独立构建，将 `Violet-0.2.0-source.tar.gz` 解压到新的空目录，使用源包里的 `Cargo.lock` 和已准备好的依赖缓存。先保证 `cargo` 与 `rustc` 对应清单中的工具链。构建目录应为空。不要把老工程中的 `target/release` 复制到新工程中。
