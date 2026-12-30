Strelitzia 0.2.5  ·  Windows x64
鹤望兰，AI 时代的轻量级个人编辑工作站

使用 Windows 10 或 Windows 11 的 64 位版本，显卡驱动需要支持 Direct3D 11。
首页点「打开示例」可试用六种文档，保存时再选位置。
按 Ctrl+O 选择文件，按 Ctrl+Shift+O 打开文件夹。也可以把文件拖入窗口。

ZIP 版请先完整解压，然后运行 Violet.exe。Examples 目录包含排版、表格、代码、
图表、电子书以及合成的对话轨迹。安装版会在开始菜单中添加 Strelitzia，桌面快捷方式可选。
两种版本共用当前用户的配置与恢复草稿。
为兼容旧版快捷方式、脚本及升级程序，主程序继续使用 Violet.exe 文件名。

完整版内置轨迹和 SSH。Lite 版在设置中打开“离线模块”，分别选择与当前发行版
匹配的 trajectory 和 ssh .vmod 文件。安装后当前窗口即可使用。两种安装包使用
同一个安装位置，切换版本前应保存并退出。卸载应用保留个人设置、草稿和模块目录。

运行代码与电子书
  Ctrl+F5          在确认后运行当前本地源文件，首次可按语言启用模块
  Shift+F5         停止运行，Ctrl+J 收起或展开输出
  Ctrl+Shift+M     管理语言模块。解释器或编译器需自行安装并加入 PATH。
  Ctrl+F           在 EPUB、FB2 或 PDF 中搜索
  Ctrl+Alt+H       高亮选区，PDF 可直接拖动框选，Ctrl+Alt+Q 切换文字选择
  Ctrl+Alt+C       添加评论，Ctrl+Enter 保存
  Ctrl+Alt+Y       查看批注并返回原文
只运行可信代码，程序具有当前用户的本机权限。未保存的编辑使用临时副本。
EPUB、FB2、CBZ 与独立 PDF 的批注单独保存在本机 reading-v1 目录，原书不变。

常用操作
  F10              主菜单
  Shift+F10        文档菜单，也可右键点击编辑区
  Ctrl+P           查找文件，输入 > 搜索命令，Tab 切换分类
  Ctrl+Alt+O       新建 SSH 连接
  Ctrl+Shift+B     展开或收起右侧大纲
  Ctrl+S           保存当前文档
  Ctrl+Alt+S       保存全部修改
  Ctrl+Shift+S     另存为
  Ctrl+Z           撤销
  Ctrl+Shift+F     搜索文件名和正文，可只查其中一项
  Ctrl+Shift+H     勾选替换，Ctrl+Enter 应用到缓冲区，再按需手动保存
  Ctrl+Shift+M     离线模块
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
仓库状态需要 Git for Windows，远程目录需要 OpenSSH 客户端。
在左侧「远程」中新建连接，支持别名与 ssh://user@host:port/path。
使用支持 SSH_ASKPASS_REQUIRE 的 OpenSSH 版本，可输入密码或私钥口令。
首次连接请核对主机指纹。密码仅在本次认证使用，最近记录可逐一移除。

配置文件位于 %APPDATA%\Violet\settings.toml。
恢复草稿位于 %LOCALAPPDATA%\Violet\State，草稿以明文保存。
卸载时保留配置、草稿和用户文档。退出前请先保存需要保留的内容。
覆盖本地文件时，系统会在同一目录的 .violet-save-* 子目录中临时保留旧件。
正常保存会清除旧件。如果恢复时同名位置已被占用，Strelitzia 会保留备份并报告路径。
此时请检查两个版本，确认内容后再处置备份。

随附 Fonts-OFL.txt 和 ThirdPartyNotices.txt，分别列出内嵌中文字体及第三方组件的授权信息。
