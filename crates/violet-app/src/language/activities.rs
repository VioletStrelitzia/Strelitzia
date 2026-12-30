//! Reading, table previews, code execution and offline packages.
pub(super) fn chinese(label: &str) -> &str {
    match label {
        "Invalid PalmDOC or MOBI book" => "MOBI 或 PalmDOC 记录损坏或不完整。",
        "Palm database too large" => "Palm 文件过大。",
        "Palm book text exceeds 64 MiB or is empty" => "这本书没有正文，或正文超过了 64 MiB。",
        "HUFF/CDIC compression requires conversion to EPUB" => {
            "暂不支持 HUFF/CDIC 压缩，请使用 EPUB 版本。"
        }
        "Unsupported PalmDOC compression" => "暂不支持这种 PalmDOC 压缩方式。",
        "Unsupported MOBI text encoding" => "暂不支持这本 MOBI 的文字编码。",
        "KF8 books require conversion to EPUB" => {
            "暂不支持纯 KF8 格式，请使用 EPUB 或传统 MOBI 版本。"
        }
        "Book has no readable chapters" => "书中没有可读取的章节。",
        "Sheets and arrays" => "切换工作表或数组",
        "Previous sheet or array" => "上一张表或数组",
        "Next sheet or array" => "下一张表或数组",
        "Go to cell" => "跳转到单元格",
        "Enter an existing cell, for example B2." => "请输入当前表中已有的单元格，如 B2。",
        "Filter by selected value" => "仅看同值行",
        "Clear filter" => "清除筛选",
        "Choose a data cell to filter" => "请先选中数据单元格。",
        "Selection to CSV" => "选区转 CSV",
        "Copy cells" => "复制单元格区域",
        "Cells copied" => "已复制单元格区域",
        "Selected cells exceed the copy limit" => "选区超出复制上限，请缩小选区。",
        "Edit CSV copy" => "编辑 CSV 副本",
        "CSV draft contains cached values or formula text. Review before opening in a spreadsheet." => {
            "CSV 草稿包含公式缓存值或公式文本。请核对后再用其他表格软件打开。"
        }
        "Editable CSV copy. Save as a separate file." => {
            "已生成可编辑 CSV 副本，请另存为独立文件。"
        }
        "Read-only preview. Use Edit CSV copy to make changes." => {
            "当前为只读预览。点击「编辑 CSV 副本」再修改。"
        }
        "Filtered" => "已筛选",
        " row groups" => " 个行组",
        "Original shape" => "原始维度",
        "The sheet is empty" => "当前工作表没有数据",
        "Preview data" => "预览数据",
        "Overview" => "概览",
        "Invalid Parquet metadata" => "Parquet 文件元数据无效或已加密。",
        "Parquet metadata exceeds 8 MiB" => "Parquet 文件元数据超过 8 MiB。",
        "Use the installed library for this file only. Read up to 1,000 rows and 128 columns per preview. No packages will be installed." => {
            "仅为当前文件调用已安装的本机库。每次最多预览 1,000 行、128 列，不会安装软件。"
        }
        "Install Python 3 and add it to PATH" => "请安装 Python 3 并加入 PATH 后重试。",
        "Install xlrd in your Python 3 environment" => {
            "当前 Python 3 缺少 xlrd。安装后可预览 XLS。"
        }
        "Install PyArrow 21+ in your Python 3 environment" => {
            "当前 Python 3 缺少 PyArrow 21 或更新版本，安装后可预览数据。"
        }
        "File changed. Reopen it to refresh the preview." => "原文件已变化，请重新打开后预览。",
        "Data preview failed" => "数据预览失败，请检查文件与本机库版本。",
        "Expected an Excel 97–2003 workbook" => {
            "需要 Excel 97–2003 的 XLS 文件。可另存为 XLSX 后打开。"
        }
        "Expected a Feather V2 or Arrow IPC file" => "请选择 Feather V2 或 Arrow IPC 文件。",
        "Partial preview" => "部分预览",
        "Invalid workbook" => "无法读取工作簿，请检查文件内容和格式。",
        "Choose a local workbook" => "请选择本地工作簿或数据文件。",
        "Workbook index exceeds the limit" => "工作簿索引超出预览上限。",
        "Cannot read workbook XML" => "工作表内容无效或超过预览限制。",
        "Encrypted or legacy workbook. Open an unprotected XLSX copy." => {
            "文件已加密或使用旧格式。请打开未加密的 XLSX 副本。"
        }
        "No readable sheets or arrays" => "没有可以打开的工作表或数组。",
        "First row exceeds preview limits" => "第一行已超过安全预览上限。",
        "Table preview unavailable" => "无法生成表格预览。",
        "Unsupported NumPy dtype" => "暂不支持该 NumPy 数据类型。",
        "Invalid NumPy array" => "NumPy 数组头或数据长度无效。",
        "Object arrays are not supported. Pickle is never loaded." => {
            "不支持对象数组，未加载 Pickle。可另存为数值或文本数组。"
        }
        "Fortran array exceeds the transpose limit" => "列优先数组过大，请使用 C 顺序副本。",
        "Formula values are cached or shown as text. Nothing is recalculated." => {
            "显示文件内缓存的值，无缓存时显示公式原文。不重算公式。"
        }
        "Book contents" => "图书目录",
        "Table of contents" => "目录",
        "Go to chapter or page" => "跳转到章节或页码",
        "Enter a number in the range shown." => "请输入提示范围内的编号。",
        "Export to Markdown" => "导出为 Markdown",
        "Export annotations to Markdown" => "导出批注为 Markdown 草稿",
        "No annotations yet" => "还没有批注",
        "Annotation draft created. Save as a separate file." => {
            "已生成批注草稿，请另存为独立文件。"
        }
        "Select text" => "选文字",
        "Area" => "框选",
        "Hide detail" => "收起批注详情",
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
        _ => execution(label),
    }
}

fn execution(label: &str) -> &str {
    match label {
        "Run code" => "运行代码",
        "Modules and runtimes" => "模块与运行环境",
        "Open offline package" => "打开离线包",
        "Refresh tools" => "重新检测本机工具",
        "Verified" => "校验通过",
        "Enabled" => "已启用",
        "Missing tool" => "缺少工具",
        "Not found on PATH" => "在 PATH 中未找到",
        "Install missing" => "补齐语言模块",
        "Install missing languages or choose one below. Disabled languages stay off." => {
            "可一键补齐缺少的语言，也可在下方单独安装。已停用的模块保持停用。"
        }
        "Invalid language bundle" => "语言包不完整或与本版本不匹配，可直接在下方按语言安装。",
        "Invalid module length" => "模块文件为空或过大。",
        "Choose a local .vmod or runners.zip" => "请选择本地 .vmod 文件或语言包 runners.zip。",
        "Language modules installed" => "语言模块已安装，已停用的模块保持停用。",
        "Language modules are included. Install the compiler or runtime separately on PATH." => {
            "语言模块已随软件提供，可按需安装。编译器或解释器需另装并加入 PATH。"
        }
        "Install the tool and restart Strelitzia if PATH changes. Nothing has run." => {
            "请安装所需工具。如果更改了 PATH，请重启 Strelitzia 后再试。本次未运行代码。"
        }
        "Runtime changed. Run again." => "运行环境已变化，请重新选择运行。",
        "Run again" => "重新运行",
        "Jump to source line" => "跳转到源码行",
        "Install languages individually. Runtimes and compilers use your PATH." => {
            "按语言安装模块。需要事先将对应解释器或编译器加入 PATH。"
        }
        "Run" => "运行",
        "Run current file" => "运行当前文件",
        "Install and run" => "启用并运行",
        "Enable the included language module. No download is needed." => {
            "将启用随软件提供的语言模块，无需另行下载。"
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
        "Enter a line for the running program" => "向运行中的程序输入一行",
        "Input exceeds 8 KiB" => "单行输入最多 8 KiB",
        "Program ended · Esc to close" => "程序已结束 · Esc 关闭输入",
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
        _ => label,
    }
}
