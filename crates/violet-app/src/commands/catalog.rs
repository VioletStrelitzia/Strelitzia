//! One source for menu groups, shortcuts, palette aliases, icons and availability.
use super::*;
use crate::icons::Icon;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Group {
    File,
    Edit,
    View,
    Workspace,
    Help,
}

#[derive(Clone, Copy)]
enum Needs {
    Always,
    Roots,
    Document,
    Selection,
    Copyable,
    Text,
    EditableText,
    Writable,
    Dirty,
    Closed,
    Split,
    Data,
    TraceFile,
    Trace,
    Log,
    Pages,
    Markdown,
    Source,
    Code,
    Rich,
    TeX,
    Pdf,
    PdfDocument,
    Reading,
    Book,
    Workbook,
    Assisted,
    Runnable,
    Running,
    Console,
    Stdin,
}

pub struct Spec {
    pub id: &'static str,
    pub label: &'static str,
    pub chord: &'static str,
    pub group: Group,
    pub icon: Icon,
    needs: Needs,
    aliases: &'static str,
}
impl Spec {
    pub fn available(&self, v: &Violet) -> bool {
        use Needs::*;
        let path = v.panes.get(v.active).map(|p| p.path.as_path());
        let doc = path.and_then(|p| v.docs.get(p));
        match self.needs {
            Always => true,
            Roots => !v.roots.is_empty(),
            Document => doc.is_some(),
            Selection => v.writable() && !v.data_mode() && v.has_selection(),
            Copyable => doc.is_some_and(|d| {
                if v.data_mode() {
                    d.model().is_some()
                } else {
                    v.has_selection()
                }
            }),
            Text => doc.is_some() && !v.data_mode(),
            EditableText => v.writable() && !v.data_mode(),
            Dirty => v.docs.values().any(FileDoc::unsaved),
            Writable => doc.is_some() && v.writable(),
            Closed => !v.navigation.closed.is_empty(),
            Split => v.panes.len() > 1,
            Data => doc.is_some_and(|d| d.template().is_some()),
            TraceFile => doc.is_some_and(FileDoc::supports_traces),
            Trace => v.data_mode() && doc.is_some_and(|d| d.timeline().is_some()),
            Log => doc.is_some_and(|d| d.log.is_some()),
            Pages => doc.is_some_and(|d| d.pages.is_some()),
            Markdown => path.is_some_and(markdown),
            Source => doc.is_some() && v.pane().mode == Mode::Source,
            Code => doc.is_some_and(|d| d.language().is_some()) && v.pane().mode == Mode::Source,
            Rich => path.is_some_and(|p| v.current().rich(p) && v.sheet().is_none()),
            Workbook => v.sheet().is_some(),
            Assisted => v.sheet().is_some_and(|m| m.reader().is_some()),
            TeX => path.is_some_and(tex::is_tex),
            PdfDocument => path.is_some_and(|p| tex::is_pdf(p) && v.showing_pdf(p)),
            Pdf => path.is_some_and(|p| v.showing_pdf(p)),
            Reading => v.reading().is_some(),
            Book => v.book().is_some(),
            Runnable => !v.running() && v.runner().is_some(),
            Running => v.running(),
            Console => v.console.is_some(),
            Stdin => v
                .console
                .as_deref()
                .is_some_and(crate::run::Console::accepts_input),
        }
    }
    pub fn visible_label(&self, v: &Violet) -> &'static str {
        match self.id {
            "folder" if !v.roots.is_empty() => "Add folder…",
            "line" if v.reading().is_some() => "Go to chapter or page",
            "line" if v.sheet().is_some() => "Go to cell",
            "sheet-filter" if v.sheet().is_some_and(|s| s.filtered()) => "Clear filter",
            "replace" if v.data_mode() => "Replace in source",
            "copy" if v.data_mode() => "Copy value",
            _ => self.label,
        }
    }
    pub fn matches(&self, q: &str) -> bool {
        self.id.contains(q)
            || self.aliases.contains(q)
            || self.label.to_lowercase().contains(q)
            || crate::language::chinese(self.label)
                .to_lowercase()
                .contains(q)
    }
}
pub fn spec(id: &str) -> Option<&'static Spec> {
    COMMANDS.iter().find(|c| c.id == id)
}

macro_rules! entry {
    ($id:literal, $label:literal, $key:literal, $group:ident, $icon:ident, $needs:ident, $aliases:literal) => {
        Spec {
            id: $id,
            label: $label,
            chord: $key,
            group: Group::$group,
            icon: Icon::$icon,
            needs: Needs::$needs,
            aliases: $aliases,
        }
    };
}
#[rustfmt::skip]
pub const COMMANDS: &[Spec] = &[
    entry!("quick", "Open file by name", "ctrl-p", File, Search, Always, "跳转 文件 快速打开 go to file"),
    entry!("search", "Search in workspace", "ctrl-shift-f", Workspace, Search, Always, "检索 全局 查找 全文 find grep"),
    entry!("workspace-replace", "Replace in workspace", "ctrl-shift-h", Workspace, ReplaceAll, Always, ""),
    entry!("search-open", "Search in open files", "ctrl-alt-f", Workspace, Files, Always, ""),
    entry!("open", "Open file…", "ctrl-o", File, File, Always, "电子书 漫画 阅读 打开图书 epub fb2 cbz mobi palm azw pdf ebook excel xlsx ods parquet 数据 科学 npy npz numpy"),
    entry!("sheet-preview", "Preview data", "", View, Eye, Assisted, "预览数据 结构 parquet python pyarrow xlrd"),
    entry!("sheet-list", "Sheets and arrays", "ctrl-shift-j", View, Table2, Workbook, "切换工作表 数组 worksheet array numpy excel"),
    entry!("sheet-prev", "Previous sheet or array", "", View, ChevronLeft, Workbook, ""),
    entry!("sheet-next", "Next sheet or array", "", View, ChevronRight, Workbook, ""),
    entry!("sheet-filter", "Filter by selected value", "", View, ListFilter, Workbook, "筛选 同值 取消筛选"),
    entry!("sheet-copy", "Edit CSV copy", "", File, FilePlus, Workbook, "表格 编辑副本 另存为 csv xlsx excel numpy"),
    entry!("folder", "Open folder…", "ctrl-shift-o", File, FolderOpen, Always, "打开目录 添加工作区 添加文件夹 open folder add folder"),
    entry!("book-prev", "Previous chapter", "ctrl-pageup", View, ChevronLeft, Book, "上一章 上一页 epub"),
    entry!("book-next", "Next chapter", "ctrl-pagedown", View, ChevronRight, Book, "下一章 下一页 epub"),
    entry!("reading-go", "Go to chapter or page", "", View, Locate, Reading, "跳转 章节 页码 page chapter"),
    entry!("cite", "Insert citation into note", "ctrl-alt-u", Edit, CornerDownRight, Reading, "引用 笔记 摘录 出处 cite quote markdown"),
    entry!("export-notes", "Export annotations to Markdown", "", Edit, FilePlus, Reading, "导出 摘录 笔记 高亮 评论 notes"),
    entry!("book-find", "Search in book", "", Edit, Search, Book, "全书查找 epub"),
    entry!("book-width", "Cycle reading width", "", View, AlignLeft, Book, "阅读宽度"),
    entry!("highlight", "Highlight", "ctrl-alt-h", Edit, PencilLine, Reading, "标注 划线 高亮 highlight"),
    entry!("add-note", "Comment", "ctrl-alt-c", Edit, MessageSquare, Reading, "添加评论 笔记 批注 note annotate"),
    entry!("annotations", "Annotations", "ctrl-alt-y", View, MessagesSquare, Reading, "全部高亮 评论 批注 笔记 notes annotations"),
    entry!("modules", "Offline modules", "ctrl-shift-m", Workspace, Package, Always, "插件 模块 扩展 运行代码 语言模块 编译 extensions plugins run code language python javascript typescript rust c++ java go bash ruby"),
    entry!("run-file", "Run current file", "ctrl-f5", Edit, Play, Runnable, "执行 编译 代码 运行 run code execute"),
    entry!("stop-run", "Stop program", "shift-f5", Edit, Square, Running, "停止运行 cancel"),
    entry!("run-output", "Toggle output", "ctrl-j", View, FileTerminal, Console, "终端 输出 console"),
    entry!("run-input", "Send input", "ctrl-alt-enter", Edit, CornerDownLeft, Stdin, "标准输入 stdin"),
    entry!("run-eof", "Close standard input", "", Edit, LogOut, Stdin, "eof"),
    entry!("run-copy", "Copy output", "", Edit, Copy, Console, ""),
    entry!("run-clear", "Clear output", "", Edit, Trash2, Console, ""),
    #[cfg(not(feature = "full"))]
    entry!("install-ssh", "Install SSH from path", "ctrl-alt-2", Workspace, Package, Always, ""),
    #[cfg(not(feature = "full"))]
    entry!("install-trajectory", "Install trajectory from path", "ctrl-alt-1", Workspace, Package, Always, ""),
    entry!("ssh", "Connect via SSH…", "ctrl-alt-o", Workspace, Server, Always, "ssh sftp remote host server password 远程 主机 服务器 连接 密码 登录"),
    entry!("new", "New file in focused folder", "ctrl-n", File, FilePlus, Roots, ""),
    entry!("new-folder", "New folder in focused folder", "", File, FolderPlus, Roots, ""),
    entry!("scratch", "New blank document", "ctrl-alt-n", File, SquarePen, Always, "新建文档 空白 未命名 untitled blank"),
    entry!("save", "Save", "ctrl-s", File, Save, Writable, ""),
    entry!("save-all","Save all","ctrl-alt-s",File,SaveAll,Dirty,"全部保存 一键保存 save all"),
    entry!("save-as", "Save as…", "ctrl-shift-s", File, Save, Writable, ""),
    entry!("close", "Close tab", "ctrl-w", File, X, Document, ""),
    entry!("reopen", "Reopen closed tab", "ctrl-shift-y", File, History, Closed, ""),
    entry!("pin", "Pin or unpin tab", "ctrl-shift-i", File, Pin, Document, "置顶 固定"),
    entry!("workspaces", "Recent workspaces", "ctrl-alt-p", File, History, Always, "历史 最近项目 workspace"),
    entry!("cut", "Cut", "ctrl-x", Edit, Scissors, Selection, "剪切"),
    entry!("copy", "Copy", "ctrl-c", Edit, Copy, Copyable, "复制"),
    entry!("paste", "Paste", "ctrl-v", Edit, ClipboardPaste, EditableText, "粘贴"),
    entry!("select-all", "Select all", "ctrl-a", Edit, TextSelect, Text, "全选"),
    entry!("document-menu", "Document actions", "shift-f10", Edit, Ellipsis, Document, "右键 上下文 context actions"),
    entry!("find", "Find in document", "ctrl-f", Edit, Search, Document, ""),
    entry!("find-next", "Find next match", "f3", Edit, ChevronDown, Document, ""),
    entry!("find-previous", "Find previous match", "shift-f3", Edit, ChevronUp, Document, ""),
    entry!("replace", "Replace in document", "ctrl-h", Edit, Replace, Writable, ""),
    entry!("line", "Go to line", "ctrl-g", Edit, Locate, Document, ""),
    entry!("edit", "Toggle live preview / source", "ctrl-e", View, PencilLine, Rich, ""),
    entry!("read", "Toggle reading mode", "ctrl-shift-e", View, BookOpen, Rich, ""),
    entry!("data", "Table / structure view", "", View, Table2, Data, "csv json 表格 结构"),
    entry!("trajectory", "Trajectory schema", "ctrl-shift-t", View, Route, TraceFile, "agent 轨迹 阅读器 reader"),
    entry!("trace-summary", "Trajectory statistics", "ctrl-alt-k", Edit, ChartNoAxesColumn, Trace, ""),
    entry!("trace-redact", "Redacted trajectory copy", "", Edit, FileOutput, Trace, ""),
    entry!("trace-compare", "Compare with previous trajectory", "ctrl-shift-k", Edit, Columns2, Trace, ""),
    entry!("events", "Search messages or #event", "ctrl-k", Edit, MessagesSquare, Trace, ""),
    entry!("split", "Split right", "ctrl-\\", View, Columns2, Document, ""),
    entry!("unsplit", "Merge panes and keep the active pane", "ctrl-shift-\\", View, PanelLeft, Split, ""),
    entry!("back", "Go back", "alt-left", View, ArrowLeft, Document, ""),
    entry!("forward", "Go forward", "alt-right", View, ArrowRight, Document, ""),
    entry!("sidebar", "Toggle sidebar", "ctrl-b", View, PanelLeft, Always, ""),
    entry!("outline", "Document outline", "ctrl-shift-b", View, ListTree, Always, "目录 章节 toc outline"),
    entry!("workspace-symbols", "Workspace symbols", "ctrl-t", Workspace, Braces, Always, ""),
    entry!("language-definition", "Ask configured server for definition", "", Edit, CodeXml, Code, ""),
    entry!("declarations", "Declaration candidates", "ctrl-f12", Edit, Braces, Code, ""),
    entry!("references", "Find symbol references", "shift-f12", Edit, Search, Code, ""),
    entry!("backlinks", "Backlinks", "ctrl-shift-l", Edit, Link, Markdown, ""),
    entry!("broken-links", "Broken links", "", Workspace, LinkOff, Always, ""),
    entry!("symbols", "Go to symbol in file", "ctrl-r", Edit, Braces, Code, ""),
    entry!("definition", "Find declaration in file", "f12", Edit, Locate, Code, ""),
    entry!("complete", "Complete local word", "alt-/", Edit, Complete, Code, ""),
    entry!("format", "Format selection or file", "ctrl-alt-i", Edit, TextFormat, Code, ""),
    entry!("comment", "Toggle line comment", "ctrl-/", Edit, MessageSquare, Code, ""),
    entry!("bracket", "Jump to matching bracket", "ctrl-m", Edit, Brackets, Code, ""),
    entry!("syntax", "First syntax issue", "f8", Edit, TriangleAlert, Code, ""),
    entry!("width", "Cycle reading width", "alt-w", View, AlignLeft, Rich, "宽度 排版"),
    entry!("wrap", "Toggle word wrap", "alt-z", View, WrapText, Source, ""),
    entry!("theme", "Switch light / dark", "ctrl-alt-t", View, Palette, Always, "颜色 暗色 深色 浅色 外观 appearance dark light"),
    entry!("settings", "Settings: language, theme, reading width", "ctrl-,", Help, Settings, Always, "中文 english 配置 偏好设置 settings.toml"),
    entry!("focus", "Toggle focus mode", "f11", View, Maximize, Always, ""),
    entry!("fold", "Fold / unfold block", "ctrl-shift-[", View, Fold, Document, ""),
    entry!("task", "Toggle Markdown task", "ctrl-enter", Edit, SquareCheck, Markdown, ""),
    entry!("table-insert-row", "Table: insert row below", "ctrl-alt-down", Edit, Table2, Markdown, ""),
    entry!("table-delete-row", "Table: remove current row", "", Edit, Table2, Markdown, ""),
    entry!("table-insert-column", "Table: insert column right", "ctrl-alt-right", Edit, Table2, Markdown, ""),
    entry!("table-delete-column", "Table: remove current column", "", Edit, Table2, Markdown, ""),
    entry!("undo", "Undo", "ctrl-z", Edit, Undo2, Writable, ""),
    entry!("redo", "Redo", "ctrl-shift-z", Edit, Redo2, Writable, ""),
    entry!("next", "Next tab", "ctrl-tab", View, ChevronRight, Document, ""),
    entry!("previous", "Previous tab", "ctrl-shift-tab", View, ChevronLeft, Document, ""),
    entry!("files", "Files", "ctrl-1", Workspace, Files, Always, ""),
    entry!("memory", "Document memory", "ctrl-alt-m", Help, MemoryStick, Always, ""),
    entry!("git", "Git status", "ctrl-2", Workspace, GitBranch, Always, "版本控制 修改 变更 vcs"),
    entry!("git-diff", "Working changes", "ctrl-alt-d", Workspace, FileDiff, Document, ""),
    entry!("git-staged", "Staged changes", "ctrl-alt-shift-d", Workspace, Layers, Document, ""),
    entry!("disk-copy", "Compare with disk", "", Workspace, FileDiff, Document, ""),
    entry!("refresh", "Refresh workspace", "f5", Workspace, RefreshCw, Always, ""),
    entry!("follow", "Follow log in a read-only tab", "ctrl-alt-l", File, FileTerminal, Document, ""),
    entry!("pause-log", "Pause / resume log", "ctrl-alt-space", File, Pause, Log, ""),
    #[cfg(not(windows))]
    entry!("typeset", "Compile TeX / reload PDF", "ctrl-alt-b", Edit, Play, TeX, ""),
    #[cfg(windows)]
    entry!("typeset", "Open companion PDF / reload PDF", "ctrl-alt-b", Edit, Play, TeX, ""),
    #[cfg(not(windows))]
    entry!("sync-pdf", "Locate source in PDF", "ctrl-alt-j", Edit, Locate, Pdf, ""),
    entry!("pdf-find", "Find PDF text", "", Edit, Search, Pdf, ""),
    entry!("pdf-contents", "PDF contents", "", Edit, ListTree, Pdf, ""),
    entry!("pdf-region", "Select PDF area", "", Edit, Square, Pdf, "框选 区域 高亮 scanned"),
    entry!("pdf-select", "Select PDF text", "ctrl-alt-q", Edit, TextSelect, Pdf, ""),
    entry!("pdf-flow", "Continuous scrolling", "", View, Layers, PdfDocument, "连续 滚动 单页 翻页 PDF single page"),
    entry!("pdf-prev", "Previous PDF page", "ctrl-alt-pageup", View, ChevronLeft, Pdf, ""),
    entry!("pdf-next", "Next PDF page", "ctrl-alt-pagedown", View, ChevronRight, Pdf, ""),
    entry!("pdf-out", "Zoom out PDF", "ctrl-alt--", View, Minus, Pdf, ""),
    entry!("pdf-in", "Zoom in PDF", "ctrl-alt-=", View, Plus, Pdf, ""),
    entry!("pdf-fit", "Fit PDF page", "ctrl-alt-0", View, Maximize, Pdf, ""),
    entry!("pdf-close", "Close PDF preview", "ctrl-alt-w", View, X, Pdf, ""),
    entry!("commands", "Command palette", "ctrl-shift-p", Help, Command, Always, "命令 快捷键 帮助 shortcuts"),
    entry!("next-page", "Next large-file chunk", "alt-pagedown", View, ChevronRight, Pages, ""),
    entry!("prev-page", "Previous large-file chunk", "alt-pageup", View, ChevronLeft, Pages, ""),
    entry!("reload-pages", "Reload large file", "ctrl-alt-r", View, RefreshCw, Pages, ""),
    entry!("quit", "Quit Strelitzia", "ctrl-q", File, LogOut, Always, ""),
    entry!("remote", "Remote workspaces", "", Workspace, Server, Always, "ssh sftp 远程 最近连接 历史 server"),
    entry!("source", "Source", "", View, CodeXml, Rich, ""),
    entry!("live", "Live preview", "", View, PencilLine, Rich, ""),
    entry!("examples","Open an example","",Help,BookOpen,Always,"入门 示例 试用 模板 example sample guide tutorial"),
    entry!("menu","Main menu","f10",Help,Menu,Always,"主菜单 menu"),
    entry!("about", "About Strelitzia", "", Help, Info, Always, "版本 鹤望兰 violet version"),
];
