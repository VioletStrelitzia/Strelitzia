# 开发工作流

[手册](../README.md) · [按现象定位源码](../development.md) · [测试](testing.md) · [发行](distribution.md)

## 准备一次

Linux x64 使用 Rust 1.100.1、Python 3.12+、Node 24、C/C++ 编译器及 pkg-config。桌面依赖包括 Fontconfig、FreeType、XKB、XCB、Wayland 和 Vulkan。Ubuntu 依赖清单与 Windows SDK 探测命令见[双平台工作流](../../.github/workflows/workstation.yml)。

~~~sh
cargo fetch --locked
python3 -B tools/dev.py doctor
python3 -B tools/dev.py prepare reader
~~~

准备步骤创建可复用的 Full 开发程序并验证一条桌面操作。Linux 需要 xvfb-run、xauth、xdotool、xclip、Mesa 软件 Vulkan 和 Poppler。临时用户目录与虚拟桌面不读取真实工作区。只运行核心测试时可以跳过这一步。

在已有离线环境可设置 `STRELITZIA_DEPOT`，也可以创建仅本机使用的 `target/local.toml`。其中 `depot` 指向含有 `toolchains`、`cargo-home`、`native` 及可选 `qa/sys` 的目录，路径相对仓库根目录或使用绝对路径。`native_bin` 可以指定系统 Poppler 所在的绝对目录。只使用可信、属于自己的工具目录。这些设置不进入源码包。

## 每次改动

~~~sh
python3 -B tools/dev.py check --plan
python3 -B tools/dev.py quick reader
python3 -B tools/dev.py check
python3 -B tools/dev.py check search
python3 -B tools/dev.py probe startup
~~~

- `check --plan` 给出本次 Git 变化涉及的领域和桌面操作。检查包含暂存、未暂存及未跟踪文件。被编译进程序的样例和图标也属于输入。
- `quick` 运行格式和相关小型测试。只改文档时检查内部链接和研究索引，不启动桌面。
- `check` 默认 120 秒。文档、实验工具以外的变更再执行宿主测试、一次增量构建和一条关联的 Linux 桌面操作。含 Markdown 内核改动时选 Markdown，其他混合改动优先阅读器，其次搜索、编辑、轨迹、数据。需要另一种操作时显式选择领域。
- `probe startup` 需要同配置、不同摘要的最近验证程序。初次无基线时用 `prepare`。程序身份来自 Cargo 的编译产物消息，旧版 `dist/violet` 不参与自动选择。
- 失败时查看屏幕输出和 `target/lab/last.json`。超时报告未完成。不要调大默认预算来掩盖一次依赖配置变化造成的冷构建。

### 文档内核循环

日常 `cargo build` 和 `cargo run` 使用自研 Markdown 与独立开发配置。`md-trial` 只控制试用版标识和用户数据目录。Linux 上普通 Cargo 使用上游 GPUI，测量输入调度与外部像素请用 [`md-build`](distribution.md#原生试用构建) 生成调优宿主。

~~~sh
python3 -B tools/dev.py quick markdown
python3 -B tools/dev.py check markdown
python3 -B tools/dev.py md-diff --quick
~~~

`quick markdown` 编译并测试字素边界、自研解析器、块索引与冻结投影，再运行短差分。`check markdown` 增加一次默认宿主构建和隔离窗口操作，存在同配置基线时再做小规模交替比较。结果不稳定时不推进性能基线。体积、取消、四档缩放和 100 MiB 的独立入口见[专项检查](testing.md#markdown-原生内核)。

[专用内核检查](testing.md#专用内核检查)用合成数据估算分配量、连续长段落的峰值和引用成本。它按需运行，不会自动访问私人工作区。

## 构建配置

| 模式 | 命令 | 作用 |
|---|---|---|
| 日常 | `python3 -B tools/dev.py check` | 增量开发，保留断言，普通 GPUI |
| 小范围试用 | `cargo build --locked --profile trial -p violet-app` | 优化级别 2，关闭跨单元 LTO |
| 原生试用 | `python3 -B tools/dev.py md-build` | 在当前系统的干净提交上生成一份隔离的 Full 程序，详见[试用交付](distribution.md#原生试用构建) |
| Linux 发行候选 | `VIOLET_PUBLISH=0 sh tools/verify packed` | 平台补丁、紧凑语法表、ThinLTO、符号分离，跳过复制到 dist |
| Windows | [平台说明](../windows.md#从源码构建) | 原生 MSVC 或显式选择交叉工具链 |

普通 cargo 命令沿用 Cargo 默认目标目录。手工运行相关检查时将 `CARGO_TARGET_DIR` 指向 `target/dev`，避免生成第二份开发缓存。需要分析增量构建的关键路径时再加 `--timings`。[Cargo 的耗时图说明](https://doc.rust-lang.org/cargo/reference/timings.html)

## 控制空间

~~~sh
python3 -B tools/dev.py space
python3 -B tools/dev.py space --trim
~~~

新增缓存保留 8 GiB 的总预算。参考份额为开发 3.5、打包 2、Windows 2、实验 0.5 GiB，组间可以借用。7 GiB 提醒，8 GiB 以上空间检查失败。统计按已分配块、同一文件身份计一次，Windows 没有块信息时使用文件长度。

第二条命令仅用于 Linux。先检查候选列表的统计，再显式执行。它核对 Cargo 标志、锁、文件身份和进程引用，只清理可识别的旧开发构建和超出保留份额的增量对象。不会递归删除历史资料。旧版实验与发行工具另见[资产管理](../storage.md)。
