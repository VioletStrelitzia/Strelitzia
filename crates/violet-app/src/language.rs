//! Translate presentation strings only. Commands, session modes and paths keep their IDs.
use super::Violet;
use serde::Deserialize;

#[derive(Clone, Copy, Default, Deserialize, PartialEq, Eq)]
pub(super) enum Language {
    #[default]
    #[serde(rename = "zh-CN", alias = "zh")]
    Chinese,
    #[serde(rename = "en", alias = "en-US")]
    English,
}

impl Violet {
    pub(super) fn chinese(&self) -> bool {
        self.config.language == Language::Chinese
    }

    pub(super) fn tr<'a>(&self, label: &'a str) -> &'a str {
        if self.chinese() {
            chinese(label)
        } else {
            label
        }
    }
}

// hygiene: allow-long(reason="This is the flat English to Chinese message catalog.")
pub(super) fn chinese(label: &str) -> &str {
    match label {
        "Could not clear the recovery draft" => "未能清除恢复稿，请检查状态目录",
        "Temporary folder" => "临时目录",
        "Only run trusted code. The example runs with your permissions in a temporary folder." => {
            "请只运行可信代码。示例将以你的权限在临时目录中运行。"
        }
        "Book contents" => "图书目录",
        "Previous chapter" => "上一章",
        "Next chapter" => "下一章",
        "Chapter" => "章节",
        "Search in book" => "搜索全书",
        "End of book" => "已到书末",
        "Beginning of book" => "已到书首",
        "Highlight" => "高亮",
        "Comment" => "评论",
        "Annotations" => "批注",
        "Delete annotation" => "删除批注",
        "Delete this annotation?" => "删除这条批注和高亮？",
        "Change highlight color" => "更换高亮颜色",
        "Edit comment" => "编辑评论",
        "Add comment…" => "添加评论…",
        "Discard this comment?" => "放弃未保存的评论？",
        "Comment exceeds 16 KiB" => "评论不能超过 16 KiB。",
        "Select a passage to highlight" => "请先选中要高亮的文字。",
        "Select text or drag a box on the PDF" => "请选择文字，或在 PDF 页上拖动框选区域。",
        "Selected area" => "框选区域",
        "Select PDF area" => "框选 PDF 区域",
        "Wait for the page to load" => "请等当前页面加载完成。",
        "Select a smaller passage" => "选中范围过大，请缩小选区。",
        "Enter a comment" => "请填写评论。",
        "Page note" => "整页评论",
        "Please wait…" => "请稍候…",
        "Cannot read annotations. Original data preserved." => "无法读取批注，已保留原文件。",
        "Annotations saved locally" => "批注已保存在本机",
        "Saved locally · source unchanged" => "本地保存 · 原文件未改动",
        "Annotations changed in another window. Reopen this book." => {
            "其他窗口已修改批注，请重新打开这本书。"
        }
        "Another window is saving annotations" => "其他窗口正在保存批注，请稍后再试。",
        "Annotation file too large" => "批注容量已达 4 MiB 上限。",
        "Annotation limit reached" => "批注数量已达上限。",
        "Drag an area or select text, then highlight or comment. You can also comment on a page." => {
            "框选区域或选中文字后，可以高亮或评论。未选择时可对整页写评论。"
        }
        "Select a passage and choose Highlight or Comment. Click a note to return to its place." => {
            "选中文字后，点「高亮」或「评论」。点击批注可返回原文。"
        }
        "Select a local book" => "请选择本地电子书。",
        "Invalid book archive" => "文件不是有效的电子书压缩包。",
        "Encrypted books are not supported" => "不支持加密电子书。",
        "Missing EPUB package" => "未找到 EPUB 内容清单。",
        "Missing EPUB container" => "未找到 EPUB 容器信息。",
        "Empty EPUB" => "这本 EPUB 没有可阅读的章节。",
        "Missing or external EPUB chapter" => "EPUB 有章节缺失或引用了外部内容。",
        "Book resource too large" => "图书资源超过大小限制。",
        "Invalid comic page count" => "漫画中没有可读取的图片，或页数超过上限。",
        "FictionBook too large" => "FB2 文件过大。",
        "Invalid FictionBook" => "无法识别该 FB2 图书。",
        "Book text must be UTF-8 or UTF-16" => "电子书正文需使用 UTF-8 或 UTF-16 编码。",
        "Unsafe path in book" => "电子书内的文件路径无效。",
        "Duplicate path in book" => "电子书包含重复路径。",
        "Book chapter too complex" => "本章内容过于复杂。",
        "Run code" => "运行代码",
        "Install languages individually. Runtimes and compilers use your PATH." => {
            "按语言安装模块。需要事先将对应解释器或编译器加入 PATH。"
        }
        "Run" => "运行",
        "Run current file" => "运行当前文件",
        "Install and run" => "启用并运行",
        "Enable the bundled language module. The toolchain must already be installed." => {
            "将启用对应的离线语言模块。请先在本机安装所需工具。"
        }
        "Unsaved changes run from a temporary copy. Local imports may differ." => {
            "本次运行未保存内容的临时副本，部分相对导入可能不同。"
        }
        "Only run trusted code. It has your permissions and runs in the file’s folder." => {
            "请只运行可信代码。程序以你的权限在源文件所在目录运行。"
        }
        "Stop" => "停止",
        "Stop program" => "停止程序",
        "Toggle output" => "展开或收起运行输出",
        "Input" => "输入",
        "Send input" => "发送输入",
        "Program input" => "向程序输入一行",
        "Send" => "发送",
        "Close standard input" => "结束标准输入",
        "Copy output" => "复制输出",
        "Clear output" => "清空输出",
        "Output copied" => "已复制输出",
        "Output truncated" => "输出已截断",
        "Pending output" => "等待输出",
        "Running" => "运行中",
        "Starting…" => "准备中…",
        "Stopping…" => "正在停止…",
        "Stopped" => "已停止",
        "Run timed out" => "运行超过两分钟，已停止",
        "Run failed" => "运行失败",
        "Process terminated" => "进程已终止",
        "Exit code" => "退出码",
        "Output limit reached. Program stopped." => "输出超过 256 KiB，程序已停止。",
        "Document changed. Run again." => "文档已更改，请重新运行。",
        "Choose a local source file up to 8 MiB" => "请选择不超过 8 MiB 的受支持本地源文件。",
        "Finish saving or resolve conflicts first" => "请先完成保存或解决文件冲突。",
        "Runtime or compiler not found on PATH" => {
            "未找到运行环境或编译器。请在「模块」中查看所需工具，并将它加入 PATH。"
        }
        "Cannot send input. Check the running program and line length." => {
            "发送失败，请确认程序仍在运行且单行不超过 8 KiB。"
        }
        "File changed on disk. Reopen it before running." => "磁盘文件已变化，请重新打开后运行。",
        "Enable the language module first" => "请先启用对应的语言模块。",
        "Search filenames and contents" => "搜索文件名和正文",
        "Search filenames only" => "只搜文件名",
        "Search contents only" => "只搜正文",
        "File names" => "文件名",
        "Contents" => "正文",
        "File name match" => "文件名匹配",
        "Enter opens · Alt+Enter opens to the side" => "回车打开，Alt+回车在另一栏打开",
        "First 10,000 of each type shown" => "文件名和正文各显示前 10,000 项",
        "First 10,000 filenames shown" => "仅显示前 10,000 个匹配的文件名",
        "No content matches. File names are unchanged." => "正文无匹配项，替换不会更改文件名。",
        "Replace contents only · save manually" => "仅替换正文，应用后需手动保存",
        "Apply your edit before opening the dropped files?" => {
            "打开拖入的文件前，先应用当前编辑吗？"
        }
        "Save manually" => "手动保存",
        "Open a document to use these actions." => "打开文档后可以使用这里的操作。",
        "Find messages" => "查找消息",
        "Statistics" => "统计",
        "Redact copy" => "生成脱敏副本",
        "All" => "全部",
        "Chat" => "对话",
        "Other" => "其他",
        "Go" => "跳转",
        "Create" => "创建",
        "Duplicate" => "复制",
        "Name unchanged" => "请输入不同的名称",
        "Enter a single file or folder name" => "请只输入一个有效名称，不包含路径。",
        "Enter a line number in the range shown." => "请在上面的范围内输入行号。",
        "No parent" => "无法找到上级目录",
        "Line" => "行号",
        "Source line" => "源码行号",
        "Install" => "安装",
        "New" => "新增",
        "History" => "历史",
        "Click to preview · double-click to keep open" => "单击临时预览，双击保留标签",
        "Keep this tab open when previewing another file" => "预览其他文件时保留此标签",
        "Open a Git folder to view changes and history." => {
            "打开含 Git 仓库的文件夹，查看改动和提交历史。"
        }
        "No Git repository in the open folders." => "当前文件夹中没有找到 Git 仓库。",
        "Apply this edit to the document?" => "将这次编辑应用到文档？",
        "Apply keeps your edit in the document. Discard removes just this edit." => {
            "应用后仍需手动保存。放弃只会取消本次编辑。"
        }
        "Keep editing" => "继续编辑",
        "Example copy" => "示例副本",
        "Edit cell" => "编辑单元格",
        "Enter to apply" => "回车应用",
        "Apply to document" => "应用到文档",
        "Save a copy" => "保存副本",
        "Copy" => "复制",
        "Cut" => "剪切",
        "Paste" => "粘贴",
        "Search results" => "搜索结果",
        "Dismiss match" => "清除当前匹配",
        "Search in this file" => "在文件中查找",
        "Matches" => "匹配项",
        "No document matches" => "文档中没有匹配项",
        "Next match" => "下一处",
        "Previous match" => "上一处",
        "Merge" => "合并",
        "Split" => "分栏",
        "Merge panes and keep the active pane" => "合并分栏，保留当前栏",
        "Close this pane and keep its tabs" => "关闭这一栏，保留标签",
        "Activate pane" => "切换到这一栏",
        "Preview · double-click to keep open" => "临时预览 · 双击保留",
        "Document actions" => "文档操作",
        "Save and quit" => "全部保存并退出",
        "Save all" => "全部保存",
        "Stop after this file" => "停止后续保存",
        "A file operation is in progress. Try again shortly." => "正在处理文件，请稍后重试。",
        "There are newer changes. Review before saving again." => "仍有新修改，请检查后再保存。",
        "Document changed. Saving stopped." => "文档状态已变更，后续保存已停止。",
        "Save cancelled. The window remains open." => "已取消保存，文档保持打开。",
        "Remaining saves cancelled" => "已停止后续保存",
        "All changes saved" => "已保存全部修改",
        "Switch to source for replacement?" => "切换到源码替换？",
        "Replacement changes the underlying text, including separators and quotes." => {
            "替换直接修改文件原文，可能影响分隔符和引号。"
        }
        "The replacement is empty. Changes stay in buffers until you save." => {
            "替换内容为空。删除只应用到编辑缓冲区，保存后写回原文件。"
        }
        "This item will not go to the trash." => "删除后不会进入回收站。",
        "Compare or save a copy before replacing your changes." => {
            "建议先查看差异或另存副本，再决定保留哪一版。"
        }
        "Cancelling keeps completed saves and leaves the other documents open." => {
            "停止后，已完成的保存仍然有效，其余文档保持打开。"
        }
        "Choose a location on save" => "保存时选择位置",
        "Open files" => "打开的文件",
        "Searching open tabs only" => "当前仅搜索已打开的文档",
        "No files open" => "还没有打开的文档",
        "Type to search" => "输入关键词开始搜索",
        "Empty replacement removes matches · save manually" => {
            "留空将删除命中内容，应用后仍需手动保存。"
        }
        "Remove matches" => "删除匹配内容",
        "Recent" => "最近",
        "Examples" => "示例",
        "No recent folders yet" => "还没有最近使用的文件夹",
        "No matching folders" => "未找到匹配的文件夹",
        "Open a folder to search its files" => "打开文件夹后，可以按名称查找其中的文件。",
        "Start typing a file name or path" => "输入文件名或路径查找文件",
        "No matching files" => "未找到匹配的文件",
        "No matching commands" => "没有匹配的命令",
        "No matching examples" => "没有匹配的示例",
        "Type a name or path · Alt+Enter opens to the side" => {
            "输入文件名或路径 · Alt+Enter 在另一栏打开"
        }
        "Editable copies · your files stay untouched" => {
            "每次打开一份可编辑的副本，保存时再选择位置"
        }
        "Search by action or shortcut" => "输入操作名称或快捷键查找命令",
        "Open a recent folder" => "选择文件夹加入工作区",
        "Tab switches category" => "Tab 切换类别",
        "View all" => "查看全部",
        "Open an example" => "打开示例",
        "Markdown · formulas and tasks" => "Markdown · 公式与任务清单",
        "CSV · edit a spreadsheet" => "CSV · 浏览与编辑表格",
        "Python · run and navigate code" => "Python · 运行代码与查看大纲",
        "Compiling…" => "编译中…",
        "JSON · explore a tree" => "JSON · 浏览树形结构",
        "Mermaid · edit a diagram" => "Mermaid · 编辑流程图",
        "JSONL · follow a conversation" => "JSONL · 阅读会话轨迹",
        "Example copy · choose a location when saving" => "示例副本，保存时选择位置",
        "Install the trajectory module to read this as a conversation" => {
            "安装轨迹模块后可切换到会话视图"
        }
        "Main menu" => "主菜单",
        "Files and commands" => "搜索文件与命令",
        "Quick open" => "快速打开",
        "Commands" => "命令",
        "Search files or type > for commands" => "搜索文件或输入 > 查找命令",
        "Source match" => "原文匹配",
        "Search" => "搜索",
        "Modules" => "模块",
        "The SSH module is disabled." => "SSH 模块已停用，启用后即可连接。",
        "To connect, install the matching SSH module for Strelitzia Lite." => {
            "Strelitzia Lite 需要对应版本的 SSH 离线模块。选择本地 .vmod 文件，安装后即可在此窗口连接。"
        }
        "New SSH connection" => "新建 SSH 连接",
        "Connect Git" => "连接远程 Git",
        "Recent connections" => "最近连接",
        "Clear history" => "清空记录",
        "Successful connections appear here. Passwords are never saved." => {
            "连接成功后会记住主机和目录，不保存密码。"
        }
        "Forget connection" => "忘记此连接",
        "Home directory" => "登录用户的主目录",
        "Host or alias" => "主机或别名",
        "SSH alias or ssh://user@host:port/path" => "输入别名或粘贴 ssh://user@host:port/path",
        "Username" => "用户名",
        "From SSH config" => "使用 SSH 配置",
        "Port" => "端口",
        "From SSH config, default 22" => "使用 SSH 配置，默认 22",
        "Directory" => "远程目录",
        "Authentication" => "认证方式",
        "Automatic · keys then password" => "自动尝试密钥和密码",
        "Key / SSH Agent" => "密钥或 SSH Agent",
        "Password" => "密码",
        "You will be prompted if needed. Passwords are never saved." => {
            "仅在需要时询问密码，密码不会被保存。"
        }
        "Connect" => "连接",
        "Connected" => "已连接",
        "Disconnect" => "断开连接",
        "Reconnect" => "重新连接",
        "Connect to SSH workspace" => "连接 SSH 工作区",
        "Verify the host key" => "核对主机指纹",
        "Confirm SSH request" => "确认 SSH 请求",
        "SSH password" => "输入 SSH 密码",
        "Unlock private key" => "解锁私钥",
        "SSH authentication" => "SSH 身份验证",
        "Check the fingerprint with the server administrator before trusting this host." => {
            "请向服务器管理员核对指纹。确认无误后，OpenSSH 将记录这台主机的密钥。"
        }
        "Only for this login. Nothing is saved." => "仅用于本次登录，不保存密码。",
        "Trust and connect" => "信任并连接",
        "Sign in" => "登录",
        "Confirm" => "确认",
        "Waiting for OpenSSH…" => "正在等待 OpenSSH 响应…",
        "Connecting…" => "正在连接…",
        "Could not write connection history" => "无法更新连接记录，请检查状态目录权限。",
        "SSH disconnected" => "连接已断开，编辑内容已保留。可在远程面板重新连接。",
        "Connection cancelled" => "连接已取消",
        "Password must be one line, at most 1023 bytes" => "请输入单行密码，最多 1023 字节。",
        "Paste an SSH address without a password" => "请粘贴有效的 SSH 地址，地址中不能包含密码。",
        "Invalid SSH address" => "SSH 地址格式有误",
        "Invalid SSH username" => "用户名无效，请检查 SSH 配置。",
        "Invalid SSH port" => "端口必须是 1 至 65535 之间的整数。",
        "Invalid SSH host" => "请输入有效的主机名、IP 地址或 SSH 别名。",
        "Invalid remote path" => "远程目录无效，请使用以 / 开头的路径。",
        "Use an absolute remote directory" => "请用以 / 开头的绝对路径，留空可进入主目录。",
        "SSH address too long" => "SSH 地址过长",
        "Remote Git unavailable" => "无法读取远程 Git。请确认目录为仓库且账户有命令执行权限。",
        "SSH host key changed" => {
            "主机密钥已变更，已阻止连接。请先向管理员核对指纹，再检查 known_hosts。"
        }
        "SSH host not trusted" => "主机验证失败。请核对主机名和 known_hosts 记录。",
        "SSH authentication failed" => "认证失败，请核对用户名、密钥或密码后重试。",
        "SSH host unreachable" => "主机不可达，请检查网络、主机名和端口。",
        "SFTP unavailable" => "该服务器未提供 SFTP 服务，请联系管理员。",
        "OpenSSH client missing" => "找不到 OpenSSH 客户端，请先安装并加入 PATH。",
        "Cannot start OpenSSH" => "无法启动 OpenSSH，请检查安装和执行权限。",
        "SSH timeout" => "连接超时，请检查网络或重新连接。",
        "Remote directory access denied" => "没有读取目录的权限，请更换路径或账号。",
        "Remote directory not found" => "远程目录不存在，请检查路径或留空进入主目录。",
        "Remote home unavailable" => "无法获取远程主目录，请填写绝对路径。",
        "Cannot open remote directory" => "无法打开远程目录，请检查路径和权限。",
        "SSH connection failed" => "SSH 连接失败，请检查 OpenSSH 配置与 SFTP 服务。",
        "Restore folder" => "重新添加文件夹",
        "No file selected. You can install from a path." => {
            "未选择文件。也可以点“从路径安装”，粘贴模块的完整路径。"
        }
        "File picker unavailable. Install from a path." => "无法打开文件选择器，请点“从路径安装”。",
        "Install from path…" => "从路径安装…",
        "Automatic" => "自动",
        "SSH key" => "密钥",
        "Remote Git may need a separate login." => {
            "远程 Git 可能需要单独认证。请在远程面板选择“连接远程 Git”。"
        }
        "Remote" => "远程",
        "Forget folder" => "从最近使用中移除",
        "Could not write recent folders" => "无法更新最近使用的目录",
        "Columns" => "列目录",
        "Column" => "列",
        "Outline" => "大纲",
        "No outline for this document" => "当前文档没有大纲",
        "A lightweight personal editing workstation for the AI era." => {
            "AI 时代的轻量级个人编辑工作站"
        }
        "Open folder" => "打开文件夹",
        "Check your password and try again" => "服务器再次要求认证，请检查用户名和密码。",
        "Connect via SSH" => "连接 SSH",
        "Browse commands" => "浏览全部命令",
        "No folder open" => "尚未打开文件夹",
        "Unsaved" => "未保存",
        "Conflict" => "保存冲突",
        "File" => "文件",
        "Edit" => "编辑",
        "Workspace" => "工作区",
        "View" => "视图",
        "Help" => "帮助",
        "Live preview" => "实时预览",
        "Pin tab" => "固定标签",
        "Unpin tab" => "取消固定",
        "Keep open" => "保留标签",
        "Copy file name" => "复制文件名",
        "Reveal in file tree" => "在文件树中定位",
        "Close other tabs" => "关闭其他标签",
        "Close tabs to the right" => "关闭右侧标签",
        "Close saved tabs" => "关闭所有已保存标签",
        "Toggle Markdown task" => "切换 Markdown 任务状态",
        "Table: insert row below" => "表格：在下方插入行",
        "Table: remove current row" => "表格：删除当前行",
        "Table: insert column right" => "表格：在右侧插入列",
        "Table: remove current column" => "表格：删除当前列",
        "Place the caret in a table" => "请先将光标放入表格",
        "Place the caret on a list item" => "请将光标放到列表项中",
        "The table header cannot be removed" => "表头和分隔行不能删除",
        "Keep at least one column" => "请至少保留一列",
        "Wait for the document to finish parsing" => "请等待文档解析完成",
        "Trajectory schema" => "选择轨迹格式",
        "Search messages or #event" => "搜索消息、工具或 #序号",
        "Trajectory" => "轨迹",
        "User" => "用户",
        "Assistant" => "助手",
        "System message" => "系统消息",
        "Reasoning" => "推理",
        "Tool call" => "工具调用",
        "Tool result" => "工具结果",
        "Error" => "错误",
        "Event" => "事件",
        "All events" => "全部",
        "Conversation" => "对话",
        "Tools" => "工具",
        "Turns" => "轮次",
        "Other events" => "其他",
        "Edit message" => "编辑消息",
        "Ctrl+Enter applies changes · Esc cancels" => "Ctrl+Enter 应用修改，Esc 取消",
        "Detect automatically" => "自动识别",
        "Ordinary JSON tree" => "普通 JSON 结构树",
        "events" => "条记录",
        "Use source for large messages" => "长消息请在源码中修改",
        "Apply or cancel the message first" => "请先应用或取消这次编辑",
        "Workspace symbols" => "工作区符号",
        "Declaration candidates" => "跨文件声明候选",
        "Find symbol references" => "查找同名引用",
        "Compare" => "对照",
        "Compare with disk" => "与磁盘文件对照",
        "Disk copy" => "磁盘副本",
        "Disk copy · read only" => "磁盘副本 · 只读",
        "Working changes" => "工作区差异",
        "Staged changes" => "暂存区差异",
        "View active file at this revision" => "查看当前文件在此提交的内容",
        "Read only · Enter to go to file" => "只读 · 回车定位源文件",
        "No changes in this comparison" => "没有可显示的改动",
        "Choose a changed line" => "请选择差异中的一行",
        "Pin or unpin tab" => "固定或取消固定标签",
        "Reopen closed tab" => "重新打开已关闭标签",
        "Recent workspaces" => "最近工作区",
        "No closed files" => "没有可恢复的已关闭文件",
        "Document memory" => "文档内存",
        "Text" => "正文",
        "Undo and redo" => "撤销与重做",
        "Syntax and projections" => "语法与视图",
        "Visible layouts" => "可见排版",
        "Shared images" => "共享图像",
        "PDF and zoom tiles" => "PDF 与缩放图块",
        "Texture estimate" => "纹理估算",
        "Not loaded" => "尚未加载",
        "Show earlier tabs" => "显示前面的标签",
        "Show later tabs" => "显示后面的标签",
        "Offline modules" => "离线模块",
        "Install trajectory from path" => "从路径安装轨迹模块",
        "Install SSH from path" => "从路径安装 SSH 模块",
        "Full path to .vmod" => ".vmod 文件完整路径",
        "Uninstall" => "卸载",
        "Choose module" => "选择模块文件",
        "Built in" => "内置",
        "Not installed" => "未安装",
        "Installed" => "已安装",
        "Active" => "已启用",
        "Unavailable" => "不可用",
        "Remove on restart" => "重启后移除",
        "Disable on restart" => "重启后停用",
        "Enable" => "启用",
        "Disable" => "停用",
        "Disabled" => "已停用",
        "Module is disabled" => "模块已停用",
        "Module scheduled for removal" => "模块将在重启时卸载",
        "Wrong module, version or platform" => "模块类型、版本或平台不匹配",
        "Module digest mismatch" => "模块校验失败",
        "Select the matching local .vmod file or paste its full path. Loaded modules are removed on restart." => {
            "选择匹配的本地 .vmod 文件，或粘贴完整路径。已加载的模块将在重启时移除。"
        }
        "Trajectory and SSH are built in." => "轨迹与 SSH 已内置。",
        "Format selection or file" => "格式化选区或整个文件",
        "Use a single source selection" => "请在源码模式下选择一段文本",
        "Select up to 1 MiB" => "请选择不超过 1 MiB 的文本",
        "Find PDF text" => "搜索 PDF 正文",
        "PDF contents" => "PDF 目录",
        "Select PDF text" => "选择 PDF 文字",
        "Page" => "页",
        "Limited results" => "结果已截断",
        "No text layer on this page" => "当前页没有文本层",
        "Errors" => "错误",
        "Trajectory statistics" => "轨迹统计",
        "Redacted trajectory copy" => "生成脱敏轨迹副本",
        "Compare with previous trajectory" => "与上次查看的轨迹对照",
        "Compare by turn and role" => "按轮次和角色对比",
        "Text and identifiers removed · save a new copy" => "正文和标识已移除，请另存副本",
        "Summary · save a new copy" => "轨迹统计，请另存副本",
        "Open another trajectory first" => "请先打开另一份轨迹",
        "Ask configured server for definition" => "调用已配置的语言服务器查询定义",
        "No language server configured" => "未配置语言服务器",
        "Language server results" => "语言服务器结果",
        "Backlinks" => "反向链接",
        "Broken links" => "失效或有歧义的链接",
        "Review renamed links" => "预览重命名后的链接更新",
        "Link destinations" => "选择链接目标",
        "Link target not found" => "未找到链接目标",
        "Heading not found" => "未找到标题",
        "Go to symbol in file" => "转到文件内符号",
        "Find declaration in file" => "查找文件内声明",
        "Complete local word" => "补全文件内单词",
        "Current file" => "当前文件",
        "Toggle line comment" => "切换行注释",
        "Jump to matching bracket" => "跳至配对括号",
        "First syntax issue" => "转到首个语法问题",
        "No syntax issue reported" => "解析器未报告语法问题",
        "No matching declaration in this file" => "当前文件没有匹配的声明",
        "Unavailable in this view" => "当前视图不支持此操作",
        "This format does not allow comments" => "此格式不支持注释",
        "Select fewer lines" => "请减少所选行数",
        "Settings" => "设置",
        "Language" => "界面语言",
        "Settings: language, theme, reading width" => "设置：界面语言、主题、阅读宽度",
        "Theme" => "主题",
        "System" => "跟随系统",
        "Light" => "浅色",
        "Dark" => "深色",
        "Reading width" => "阅读宽度",
        "Fluid" => "自适应",
        "Focused" => "聚焦",
        "Full" => "全宽",
        "Restore session on startup" => "启动时恢复上次会话",
        "Open settings.toml" => "打开 settings.toml",
        "Invalid settings.toml. Fix it before saving." => {
            "settings.toml 格式有误，请修正后再保存。"
        }
        "Save or close the edited settings.toml first." => {
            "请先保存或关闭正在编辑的 settings.toml。"
        }
        "Could not write settings.toml. Check file permissions or external changes." => {
            "无法写入 settings.toml，请检查权限或外部修改。"
        }
        "Only applied to this window" => "仅本窗口生效",
        "Open file by name" => "按名称打开文件",
        "Replace in workspace" => "在工作区替换",
        "Skipped" => "已跳过",
        "Apply selected" => "应用所选",
        "Deselect all" => "取消全选",
        "Select all" => "全选",
        "Search text" => "搜索内容",
        "Replacement" => "替换为",
        "Files to include" => "包含文件",
        "Files to exclude" => "排除文件",
        "Regular expression" => "正则表达式",
        "File filters" => "文件筛选",
        "Refresh results" => "刷新结果",
        "In buffers only · save manually" => "仅改缓冲区，需手动保存",
        "No results" => "无匹配项",
        "Search…" => "搜索…",
        "First 10,000 matches only" => "仅列出前 10,000 项",
        "Select at most 256 files per batch" => "每次最多选择 256 个文件",
        "Select at most 100 MiB of unopened files" => "未打开的文件合计不能超过 100 MiB",
        "Open the recovery draft first" => "请先打开恢复稿",
        "File identity or permissions changed" => "文件标识或权限已更改",
        "File changed on disk" => "磁盘文件已变化，请重新搜索",
        "Document closed · search again" => "文档已关闭，请重新搜索",
        "Search workspace" | "Search in workspace" => "搜索工作区",
        "Search open files" | "Search in open files" => "搜索已打开的文件",
        "Search folder" => "搜索文件夹",
        "Open file…" => "打开文件…",
        "Open file" => "打开文件",
        "Add folder…" => "添加文件夹…",
        "Add folder" => "添加文件夹",
        "Add SSH workspace…" => "添加 SSH 工作区…",
        "SSH workspace" => "SSH 工作区",
        "New document" => "新文档",
        "New scratch document" => "新建临时文档",
        "Save" => "保存",
        "Save as…" => "另存为…",
        "Close tab" => "关闭标签页",
        "Find in document" => "在文档中查找",
        "Find next match" => "查找下一个",
        "Find previous match" => "查找上一个",
        "Replacing edits the source text and switches this pane to source." => {
            "替换将切换到源码，直接修改原文中的匹配内容。"
        }
        "Replace in source" => "切到源码替换",
        "Replace in document" => "在文档中替换",
        "Go to line" => "跳转到行",
        "Toggle live preview / source" => "切换实时预览与源码",
        "Toggle reading mode" => "切换阅读模式",
        "Table / structure view" => "表格 / 结构视图",
        "Table" => "表格",
        "Structure" => "结构",
        "Edit value" => "编辑值",
        "Copy value" => "复制值",
        "Apply" => "应用",
        "Show source" => "查看源码",
        "No records yet" => "文件中还没有记录",
        "Too large for this view" => "内容超出结构视图的容量限制",
        "Edit this value in source" => "请在源码中编辑此值",
        "Invalid value" => "值的格式有误",
        "Use source for long or multiline values" => "过长或多行内容请在源码中编辑",
        "Enter to apply · Esc to cancel" => "回车应用 · Esc 取消",
        "Keep quotes around strings · Enter to apply" => {
            "按原文件语法输入，保留字符串引号 · 回车应用"
        }
        "Split right" => "向右分屏",
        "Close split" => "关闭分屏",
        "Go back" => "后退",
        "Go forward" => "前进",
        "Toggle sidebar" => "切换侧栏",
        "Document outline" => "文档大纲",
        "Cycle reading width" => "切换阅读宽度",
        "Toggle word wrap" => "切换自动换行",
        "Switch light / dark" => "切换浅色与深色主题",
        "Toggle focus mode" => "切换专注模式",
        "Fold / unfold block" => "折叠或展开区块",
        "Undo" => "撤销",
        "Redo" => "重做",
        "Next tab" => "下一个标签页",
        "Previous tab" => "上一个标签页",
        "Files" => "文件",
        "Git status" => "Git 状态",
        "Refresh workspace" => "刷新工作区",
        "Follow log in a read-only tab" => "在只读标签页中跟随日志",
        "Pause / resume log" => "暂停或继续跟随日志",
        "Compile TeX / reload PDF" => "编译 TeX 或重新加载 PDF",
        "Open companion PDF / reload PDF" => "打开同名 PDF 或重新加载 PDF",
        "The Windows PDF component is unavailable. Use your system PDF viewer." => {
            "Windows PDF 组件不可用，请使用系统 PDF 阅读器打开此文件。"
        }
        "Cannot read the selected PDF" => "无法读取所选 PDF，请检查文件路径与访问权限。",
        "Cannot open PDF. Check the file and its password protection." => {
            "无法打开 PDF，请检查文件是否损坏或受到密码保护。"
        }
        "Compile externally and open the PDF next to the TeX source" => {
            "请先在外部编译，在 TeX 源文件旁生成同名 PDF"
        }
        "Locate source in PDF" => "在 PDF 中定位源码",
        "Previous PDF page" => "PDF 上一页",
        "Next PDF page" => "PDF 下一页",
        "Zoom out PDF" => "缩小 PDF",
        "Zoom in PDF" => "放大 PDF",
        "Fit PDF page" => "适应 PDF 页面",
        "Close PDF preview" => "关闭 PDF 预览",
        "Command palette" => "命令面板",
        "Next large-file chunk" => "大文件下一块",
        "Previous large-file chunk" => "大文件上一块",
        "Reload large file" => "重新加载大文件",
        "Quit Strelitzia" => "退出 Strelitzia",
        "About Strelitzia" => "关于 Strelitzia",
        "New blank document" => "新建空白文档",
        "Open folder…" => "打开文件夹…",
        "Remote workspaces" => "远程工作区",
        "Connect via SSH…" => "连接 SSH…",
        "Minimize" => "最小化",
        "Maximize" => "最大化",
        "Close" => "关闭",
        "Source" | "source" => "源码",
        "Live" | "live" => "实时预览",
        "Reading" => "阅读",
        "Read only" => "只读",
        "Preview" => "预览",
        "Log" => "日志",
        "Local" => "本地",
        "Paused" => "已暂停",
        "Unavailable · retrying" => "暂不可用，正在重试",
        "No repositories" => "没有仓库",
        "First page" => "首页",
        "Previous" => "上一页",
        "Next" => "下一页",
        "Loading…" => "加载中…",
        "No commits" => "暂无提交",
        "Zoom out" => "缩小",
        "Zoom in" => "放大",
        "Fit diagram" => "适应窗口",
        "Close diagram" => "关闭图表",
        "Open" => "打开",
        "Open to the side" => "在旁边打开",
        "New file…" => "新建文件…",
        "New folder…" => "新建文件夹…",
        "New file" => "新建文件",
        "New folder" => "新建文件夹",
        "New file in focused folder" => "在聚焦文件夹中新建文件",
        "New folder in focused folder" => "在聚焦文件夹中新建文件夹",
        "Duplicate file" => "复制文件",
        "Duplicate…" => "复制文件…",
        "Find in folder…" => "在文件夹中查找…",
        "Rename…" => "重命名…",
        "Rename" => "重命名",
        "Copy path" => "复制路径",
        "Refresh" => "刷新",
        "Remove from workspace" => "从工作区移除",
        "Delete…" => "删除…",
        "Cancel" => "取消",
        "Delete" => "删除",
        "Discard" => "放弃修改",
        "Discard all" => "放弃全部修改",
        "Unsaved changes in open files" => "打开的文件中还有未保存的修改",
        "Reload" => "重新加载",
        "Overwrite" => "覆盖",
        "Command" => "命令",
        "Find" => "查找",
        "With" => "替换为",
        "Replace" => "替换",
        "Replace all" => "全部替换",
        "Match case" => "区分大小写",
        "Whole word" => "全词匹配",
        "Document changed · search again" => "文档已更改，请重新查找",
        "Document changed" => "文档已更改",
        "10,000+ · narrow query" => "超过一万项，请缩小查找范围",
        "No matches" => "无匹配结果",
        "Over 10,000 matches · narrow query" => "匹配项超过一万，请缩小查找范围",
        "Replacement exceeds 16 MiB" => "替换内容超过 16 MiB",
        "Focused column" => "聚焦宽度",
        "Full width" => "全宽",
        "Fluid width" => "自适应宽度",
        "Saving…" => "正在保存…",
        "Saved" => "已保存",
        "Saved · newer edits pending" => "已保存，后续编辑尚未保存",
        "Reloaded" => "已重新加载",
        "Updating…" => "正在更新…",
        "File already open" => "文件已打开",
        "File operation in progress" | "Another file operation is in progress" => "文件操作进行中",
        "Protected workspace or open changes" => "工作区受保护或有未保存的修改",
        "Destination already open · original tab retained" => "目标已打开，已保留原标签页",
        "Drop up to 32 items at a time" => "每次最多拖入 32 项",
        "Open a text file first" => "请先打开文本文件",
        "File changed · reload to continue" => "文件已更改，请重新加载",
        "File location changed · reopen it from the file tree" => {
            "文件位置已变更，请从文件树重新打开"
        }
        "Changed on disk · local edits preserved" | "Conflict · local changes preserved" => {
            "文件已在外部更改，已保留本地修改"
        }
        "Recovered draft · original unchanged" => "已恢复草稿，原文件未变更",
        "Original protected; draft retained in recovery directory" => {
            "已保护原文件，草稿保留在恢复目录中"
        }
        "Verifying last save…" => "正在核实上次保存结果…",
        "Previous save not applied; save again to retry" => "上次保存未生效，请再次保存以重试",
        "Save unconfirmed · save again to verify" => "保存结果未知，请再次保存以核实",
        "Could not open file picker" => "无法打开文件选择器",
        "Could not open save dialog" => "无法打开保存对话框",
        "Line outside loaded pages" => "目标行不在已加载范围内",
        "Compile the current revision first" => "请先编译当前版本",
        "Select a local TeX source or PDF" => "请选择本地 TeX 源文件或 PDF",
        "Select a local PDF" => "请选择本地 PDF",
        "Background job failed" => "后台任务失败",
        "Save queue full; retry" => "保存队列已满，请重试",
        "File queue busy" | "Folder queue busy" => "文件队列忙，请重试",
        "Search queue busy" => "搜索队列忙，请重试",
        "Parsing queue busy" => "解析队列忙，请重试",
        "Build queue busy" => "编译队列忙，请重试",
        "Sync queue busy" => "同步队列忙，请重试",
        "Git queue busy" => "Git 队列忙，请重试",
        _ => label,
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn palette_has_chinese_names() {
        for spec in crate::commands::COMMANDS {
            assert_ne!(super::chinese(spec.label), spec.label);
        }
        use violet_document::Mode;
        for mode in [Mode::Source, Mode::Live, Mode::Reading] {
            assert_ne!(super::chinese(mode.name()), mode.name());
        }
    }
}
