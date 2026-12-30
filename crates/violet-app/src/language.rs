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

pub(super) fn chinese(label: &str) -> &str {
    match label {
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
        "Search workspace" | "Search in workspace" => "搜索工作区",
        "Search open files" | "Search in open files" => "搜索已打开的文件",
        "Search folder" => "搜索文件夹",
        "Open file…" => "打开文件…",
        "Open file" => "打开文件",
        "Add folder…" => "添加文件夹…",
        "Add folder" => "添加文件夹",
        "Add SSH workspace…" => "添加 SSH 工作区…",
        "SSH workspace" => "SSH 工作区",
        "New document" => "新建文档",
        "New scratch document" => "新建临时文档",
        "Save" => "保存",
        "Save as…" => "另存为…",
        "Close tab" => "关闭标签页",
        "Find in document" => "在文档中查找",
        "Find next match" => "查找下一个",
        "Find previous match" => "查找上一个",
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
        "Quit Violet" => "退出 Violet",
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
        for (_, label, _) in crate::commands::COMMANDS {
            assert_ne!(super::chinese(label), *label);
        }
        use violet_document::Mode;
        for mode in [Mode::Source, Mode::Live, Mode::Reading] {
            assert_ne!(super::chinese(mode.name()), mode.name());
        }
    }
}
