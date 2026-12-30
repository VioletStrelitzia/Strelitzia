Violet  ·  Windows x64

使用 Windows 10 或 Windows 11 的 64 位版本，显卡驱动需要支持 Direct3D 11。
首次打开时，按 Ctrl+O 选择文件，按 Ctrl+Shift+O 打开文件夹。也可以把文件拖入窗口。

ZIP 版请先完整解压，然后运行 Violet.exe。Examples 目录包含排版、表格、代码、
图表以及合成的对话轨迹。安装版会在开始菜单中添加 Violet，桌面快捷方式可选。
两种版本共用当前用户的配置与恢复草稿。

常用操作
  Ctrl+S           保存
  Ctrl+Shift+S     另存为
  Ctrl+Z           撤销
  Ctrl+E           切换源码与原位编辑
  Ctrl+Shift+E     切换阅读模式
  Ctrl+\           并排查看
  Ctrl+Tab         切换标签
  Alt+Z            切换软换行
  Ctrl+Shift+T     选择轨迹结构
  Ctrl+Shift+P     打开命令面板

Markdown 公式、Mermaid 和 Zstandard 压缩轨迹都可以离线使用。编辑重要轨迹前
请先复制原件。打开 .jsonl.zst 或 .ndjson.zstd 后，请另存为未压缩的文本。
查看本地 PDF 使用 Windows 系统组件。TeX 源文件请先在外部编译，Ctrl+Alt+B
打开同目录的同名 PDF。此版本不包含 Linux 的 TeX 编译隔离环境和 SyncTeX。
仓库状态需要 Git for Windows，远程目录需要可使用密钥登录的 OpenSSH 客户端。

配置文件位于 %APPDATA%\Violet\settings.toml。
恢复草稿位于 %LOCALAPPDATA%\Violet\State，草稿以明文保存。
卸载时保留配置、草稿和用户文档。退出前请先保存需要保留的内容。

随附 Fonts-OFL.txt 和 ThirdPartyNotices.txt，分别列出内嵌中文字体及第三方组件的授权信息。
