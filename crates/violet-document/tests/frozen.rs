//! Fixed by the 0602082 implementation, before introducing either adapter.
use std::fmt::Write as _;
use violet_core::{Rope, line_range};
use violet_document::{Document, Mode};

const CASES: &[&str] = &[
    "# 研究 *记录*\r\n\r\n**说明。**这里的 🌱 `代码` 不能被转义。\r\n",
    "A [label](book.md#ch) and [[题名#章节|读]] ![图](fig.png)\n",
    "引用[笔记][id]、[^a]。\n\n[id]: topic.md\n[^a]: 脚注\n",
    "> 这段话\n> *斜体* 和 ~~删除~~\n\n- [x] 完成\n  - 子项\n",
    "| 甲 | 乙 |\n|:---|---:|\n| **粗体** | `code`<br>第二行 |\n| x\\|y | $P(x,y)$ |\n",
    "公式 $P(x,y)$ 和 \\(x^2\\)，`$u$`。\n\n$$x+y$$\n",
    "```text\n---\n**代码。**保留\n```\n\n    缩进\n",
    "```mermaid\ngraph LR\nA-->B\n```\n\n读图\n",
    "Title\n=====\n\n## 子节\n\n正文\n\n---\n",
    "中文\t**加粗**和 *逐字*，e\u{301}، مرحبا 🐦‍🔥",
    "[第 7 页](@books/蝶.pdf#page=7&mark=000000000000000a)\n",
    "a **unclosed\n\n<pre>\n裸 **保留**\n</pre>\n",
];
fn digest(src: &str) -> String {
    let t = Rope::from_str(src);
    let d = Document::markdown(&t, || false);
    let mut out = format!("{:?}:{:?}\n", d.outline, d.folds);
    for n in 0..t.len_lines() {
        let r = line_range(&t, n);
        for (mode, at) in [
            (Mode::Source, None),
            (Mode::Reading, None),
            (Mode::Live, None),
        ]
        .into_iter()
        .chain(
            src[r.clone()]
                .char_indices()
                .map(|(i, _)| (Mode::Live, Some(i + r.start))),
        ) {
            let p = d.line(&t, n, mode, at, 0);
            writeln!(out, "{p:?}").unwrap();
            for (i, _) in p.text.char_indices() {
                write!(out, "{} ", p.source(i)).unwrap();
            }
            for (i, _) in src[r.clone()].char_indices() {
                write!(out, "{} ", p.visible(r.start + i)).unwrap();
            }
        }
    }
    blake3::hash(out.as_bytes()).to_hex().to_string()
}

#[test]
fn original_workstation_projections() {
    let values = include_str!("frozen.txt").lines().collect::<Vec<_>>();
    assert_eq!(values.len(), CASES.len());
    for (i, case) in CASES.iter().enumerate() {
        assert_eq!(digest(case), values[i], "baseline case {i}");
    }
}
