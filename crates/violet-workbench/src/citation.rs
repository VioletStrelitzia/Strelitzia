//! Portable Markdown links. Resolution must do no I/O on sleeping volumes.
use percent_encoding::{AsciiSet, CONTROLS, percent_decode_str, utf8_percent_encode};
use std::{
    collections::BTreeMap,
    path::{Component, Path, PathBuf},
};
use violet_reader::Passage;

pub type Libraries = BTreeMap<String, PathBuf>;
const ESCAPE: &AsciiSet = &CONTROLS
    .add(b' ')
    .add(b'%')
    .add(b'(')
    .add(b')')
    .add(b'#')
    .add(b'?')
    .add(b'[')
    .add(b']')
    .add(b'<')
    .add(b'>')
    .add(b'&')
    .add(b'@')
    .add(b'"')
    .add(b'\'')
    .add(b'\\')
    .add(96);

pub fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 48
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}
fn encode(path: &Path) -> Option<String> {
    let mut pieces = Vec::new();
    for comp in path.components() {
        let Component::Normal(part) = comp else {
            return None;
        };
        let s = part.to_str()?;
        if s.contains(['\\', ':']) || s.chars().any(char::is_control) {
            return None;
        }
        let mut encoded = String::with_capacity(s.len());
        for ch in s.chars() {
            if ch.is_ascii() {
                encoded.extend(utf8_percent_encode(ch.encode_utf8(&mut [0; 4]), ESCAPE));
            } else {
                encoded.push(ch)
            }
        }
        pieces.push(encoded)
    }
    Some(pieces.join("/"))
}
fn owner<'a>(path: &Path, roots: &'a [PathBuf]) -> Option<&'a Path> {
    roots
        .iter()
        .filter(|r| r.is_absolute() && path.starts_with(r))
        .max_by_key(|r| r.components().count())
        .map(|r| r.as_path())
}
pub fn target(
    book: &Path,
    note: Option<&Path>,
    roots: &[PathBuf],
    libraries: &Libraries,
) -> Option<String> {
    if !book.is_absolute() {
        return None;
    }
    if let Some(note) = note.filter(|p| p.is_absolute())
        && let Some(base) = note.parent()
    {
        if base == book.parent()? {
            return encode(book.strip_prefix(base).ok()?);
        }
        if let Some(root) = owner(note, roots)
            && owner(book, roots) == Some(root)
        {
            let mut ancestor = base;
            let mut prefix = String::new();
            while !book.starts_with(ancestor) {
                if ancestor == root {
                    return None;
                }
                ancestor = ancestor.parent()?;
                prefix.push_str("../");
            }
            return Some(prefix + &encode(book.strip_prefix(ancestor).ok()?)?);
        }
    }
    let (alias, root) = libraries
        .iter()
        .filter(|(k, r)| valid_name(k) && r.is_absolute() && book.starts_with(r))
        .max_by_key(|(_, r)| r.components().count())?;
    Some(format!(
        "@{alias}/{}",
        encode(book.strip_prefix(root).ok()?)?
    ))
}

#[derive(Debug, PartialEq, Eq)]
pub struct Resolved {
    pub root: PathBuf,
    pub path: PathBuf,
    pub passage: Passage,
}

pub fn resolve(
    link: &str,
    note: &Path,
    roots: &[PathBuf],
    libraries: &Libraries,
) -> Option<Resolved> {
    let (path, fragment) = link.split_once('#')?;
    if path.len() > 16384 || fragment.len() > 160 {
        return None;
    }
    let passage = Passage::parse(fragment)?;
    let (base, root, tail) = if let Some(alias) = path.strip_prefix('@') {
        let (key, tail) = alias.split_once('/')?;
        if !valid_name(key) {
            return None;
        }
        let root = libraries.get(key)?.as_path();
        (root, root, tail)
    } else {
        let dir = note.parent()?;
        (dir, owner(note, roots).unwrap_or(dir), path)
    };
    if !base.is_absolute() || !root.is_absolute() || tail.is_empty() || tail.starts_with('/') {
        return None;
    }
    let mut result = base.to_owned();
    for encoded in tail.split('/') {
        if encoded.is_empty() {
            return None;
        }
        if encoded == ".." {
            if result == root || !result.pop() {
                return None;
            }
            continue;
        }
        if encoded == "." {
            continue;
        }
        let part = percent_decode_str(encoded).decode_utf8().ok()?;
        if part == "."
            || part == ".."
            || part.contains(['/', '\\', ':'])
            || part.chars().any(char::is_control)
        {
            return None;
        }
        result.push(part.as_ref())
    }
    if !result.starts_with(root) || result == root {
        return None;
    }
    Some(Resolved {
        path: result,
        root: root.to_owned(),
        passage,
    })
}

pub fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if "\\[]#*_!-$>+~|\u{60}<".contains(c) {
            out.push('\\')
        }
        out.push(if c.is_control() { ' ' } else { c })
    }
    out
}

pub fn quote(link: &str, caption: &str, quote: &str, comment: &str, newline: &str) -> String {
    let mut out = String::new();
    if !quote.is_empty() {
        out.push_str("> ");
        out.push_str(&plain(quote));
        out.push_str(newline);
        out.push_str(newline);
    }
    out.push('[');
    out.push_str(&plain(caption));
    out.push_str("](");
    out.push_str(link);
    out.push(')');
    out.push_str(newline);
    if !comment.is_empty() {
        out.push_str(newline);
        for line in comment.lines() {
            out.push_str(&plain(line));
            out.push_str(newline);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use violet_reader::Unit;
    #[test]
    fn portable_cross_root_and_nested_relative_links() {
        let base = std::env::current_dir().unwrap();
        let a = base.join("notes");
        let b = base.join("books");
        let note = a.join("chapter/notes.md");
        let book = b.join("拓扑 (2)#.pdf");
        let libs = Libraries::from([("books".to_owned(), b.clone())]);
        let roots = [a.clone(), b.clone()];
        let path = target(&book, Some(&note), &roots, &libs).unwrap();
        assert!(path.starts_with("@books/"));
        assert!(path.contains("拓扑%20%282%29%23.pdf"));
        let link = format!("{path}#page=42&mark=0000000000000002");
        let r = resolve(&link, &note, &roots, &libs).unwrap();
        assert_eq!(r.path, book);
        assert_eq!(r.passage.unit, Unit::Page);
        let other = base.join("library");
        let moved = Libraries::from([("books".to_owned(), other.clone())]);
        assert_eq!(
            resolve(&link, &note, &roots, &moved).unwrap().path,
            other.join("拓扑 (2)#.pdf")
        );
        let local = a.join("articles/book.epub");
        assert_eq!(
            target(&local, Some(&note), &roots, &libs).unwrap(),
            "../articles/book.epub"
        );
        assert_eq!(
            resolve("../articles/book.epub#chapter=7", &note, &roots, &libs)
                .unwrap()
                .path,
            local
        );
        assert!(target(&book, None, &roots, &Libraries::default()).is_none());
    }

    #[test]
    fn no_escape_and_no_markup_injection() {
        let root = std::env::current_dir().unwrap();
        let note = root.join("draft.md");
        let libs = Libraries::from([("books".to_owned(), root.clone())]);
        for link in [
            "@books/../a.pdf",
            "@books/%2e%2e/a.pdf",
            "@unknown/test.pdf",
            "%2Ftmp/a.pdf",
            "C:/test.pdf",
            "file://a.pdf",
            "//a.pdf",
            "../a.pdf",
            "a%5cb.pdf",
        ] {
            assert!(
                resolve(&format!("{link}#page=2"), &note, &[], &libs).is_none(),
                "{link}"
            )
        }
        let s = quote("a.pdf#page=3", "[x]", "![](p)\n# title", "**note**", "\r\n");
        assert!(!s.contains("!["));
        assert!(s.contains("[\\[x\\]](a.pdf#page=3)\r\n"));
        assert!(s.contains("\\*\\*note\\*\\*"));
    }
}
