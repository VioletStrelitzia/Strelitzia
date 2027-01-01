# 合入与发行

1. 用开发检查复现改动，代码、测试、已采用的决定及其文档一起提交。PR 和推至 main 时启动[工作流](../../.github/workflows/workstation.yml)。
2. 两个平台分别运行原生编译、常规测试、Full 和 Lite 检查。Lite 独立选择特性，使用临时状态目录依次检查无模块、损坏包、仅轨迹、仅 SSH 和同时安装。测试用模块只供本次检查。
3. 把源码整理到干净提交。源码快照只从明确列出的已跟踪路径获取，不自动捕获未审查的文件。测量资料须通过[公开清单](../research/public.sha256)核对。
4. 从当前版本构建正式程序、两个原生模块和语言配置，按[既有发行规则](../../DISTRIBUTION.md)整理到独立目录。不要覆盖旧程序、标签、校验文件和同名归档。
5. 使用 `python3 -B tools/dev.py release-check "$RELEASE_DIR"` 检查。该命令通过已登录的 GitHub CLI 核对工作区干净、远端 main 摘要、相同提交两项原生任务及汇总结果，再启动本地附件校验。直接使用离线 `tools/verify-release.py` 只能检查文件内容，不能代替发布前门禁。

工作流只读仓库，不持有发布权限，也不自动创建 Release。托管 Windows、Wine 和消费级 Windows 实机的证据分别登记。当前面向用户的下载仍是 0.2.7 r2，原构建清单见 [SOURCE.md](../../SOURCE.md)。

未来更换引擎要独立审核来源、传递依赖、许可证、平台体积、资源上限和回退。实验示例不能直接进入用户模块清单。

## 首次接入 Windows 时发现的两个边界

- [第一次运行](https://github.com/VioletStrelitzia/Strelitzia/actions/runs/52989398251)的临时文件可以通过多个等价路径访问。恢复稿索引先查原路径，未命中时再查规范路径，同时验证记录内部的文件身份。已规范化的打开流程不增加第二次文件系统读取。[恢复测试](../../crates/violet-workspace/src/storage.rs)
- [第二次运行](https://github.com/VioletStrelitzia/Strelitzia/actions/runs/52990804866)通过了文档、模块和 R8 检查，PDF 探针在读文件时返回 `0x800700A1`。Win32 可以读取包含正斜杠的路径，[StorageFile.GetFileFromPathAsync](https://learn.microsoft.com/en-us/uwp/api/windows.storage.storagefile.getfilefrompathasync) 要求反斜杠。程序和探针现在共用[路径转换](../../crates/violet-workspace/src/platform.rs)，保留 UNC 前缀和 UTF-16 编码。测试刻意保留混合分隔符的输入。

## 双引擎试用

普通 Cargo 构建和显式试用构建默认使用自研引擎。Linux `tools/verify` 的正式路径与 Windows `tools/windows/build.py --package` 继续选择参考版。发行合约显式检查相应的特性组合，不能从普通 Cargo 默认值推断发布引擎。两个平台都不允许把隔离试用程序当作正式包发布。

试用程序用 `0.3-dev` 标记，保留正式的 crate 版本和兼容标识。主程序的 `--profile-name` 分别返回 `violet-md-reference` 与 `violet-md-native`。两个配置目录包含各自的设置、模块、会话和恢复稿。**手动保存会写入当前文件**，做对照时请用副本。

在源码输入已经提交的工作目录里构建。 Linux 使用平台补丁、ThinLTO、紧凑表和独立的符号文件。Windows 由 [Windows x64 工作流](../../.github/workflows/markdown-trial.yml)在 MSVC 环境构建，检查嵌入字体、DPI 清单、D3D11 着色器、PE 结构及版本信息。该工作流只接受手动触发，附件保留五天。默认合入检查只运行验证，不会启动试用打包。

~~~sh
python3 -B tools/dev.py md-build
python3 -B tools/dev.py md-build --verify
~~~

构建器先检验依赖图，然后逐一编译两份 Full，分别运行帮助程序和模块状态检查。两份程序都通过后，才把整个当前平台目录移入 `dist/0.3-dev/markdown-engine`。`build.json` 记录提交、构建输入指纹、编译器、程序和附带文件的 SHA-256。可用 `--output` 指定另一输出目录。

在 Linux 收齐两平台时，取得对应任务的 ZIP 和 GitHub 返回的压缩包 SHA-256。使用命令 `python3 -B tools/dev.py md-build --import-windows "$ZIP" --sha256 "$SHA"`。导入器检查允许的文件集、体积、每个文件摘要、程序格式和本机相同的源码指纹，拒绝覆盖不同版本。ZIP 可在核对后作为 `windows-x64.zip` 放进对照目录。生成报告时目录内的程序、附件、报告和该压缩包会列入 `SHA256SUMS`。

[本次试用构建](https://github.com/VioletStrelitzia/Strelitzia/actions/runs/53122654016)未签名，未创建 GitHub Release。发布前仍需在 Windows 10/11 消费级设备上核对输入法、缩放、显示与正常升级。
