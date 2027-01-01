//! HTML is source content. Matching a tag never executes or renders it.
use super::LinkType;

#[derive(Clone, Copy)]
pub(crate) enum End {
    Blank,
    Match(&'static str),
    Raw,
}

fn tag_name(text: &str) -> Option<(&str, bool)> {
    let src = text.strip_prefix('<')?;
    let (src, closing) = src.strip_prefix('/').map_or((src, false), |t| (t, true));
    if !src.as_bytes().first()?.is_ascii_alphabetic() {
        return None;
    }
    let n = src
        .bytes()
        .take_while(|b| b.is_ascii_alphanumeric() || *b == b'-')
        .count();
    Some((&src[..n], closing))
}
fn special(s: &str) -> Option<&'static str> {
    if s.starts_with("<!--") {
        Some("-->")
    } else if s.starts_with("<?") {
        Some("?>")
    } else if s.starts_with("<![CDATA[") {
        Some("]]>")
    } else if s.starts_with("<!") && s.as_bytes().get(2)?.is_ascii_alphabetic() {
        Some(">")
    } else {
        None
    }
}
pub(crate) fn block(s: &str, interrupt: bool) -> Option<End> {
    if let Some(stop) = special(s) {
        return Some(End::Match(stop));
    }
    let (name, close) = tag_name(s)?;
    let tail = &s[1 + close as usize + name.len()..];
    let space = tail.is_empty() || tail.starts_with([' ', '\t', '>']);
    if !space && !tail.starts_with("/>") {
        return None;
    }
    if !close
        && space
        && ["script", "pre", "style", "textarea"]
            .iter()
            .any(|n| name.eq_ignore_ascii_case(n))
    {
        return Some(End::Raw);
    }
    if matches!(
        name.to_ascii_lowercase().as_str(),
        "address"
            | "article"
            | "aside"
            | "base"
            | "basefont"
            | "blockquote"
            | "body"
            | "caption"
            | "center"
            | "col"
            | "colgroup"
            | "dd"
            | "details"
            | "dialog"
            | "dir"
            | "div"
            | "dl"
            | "dt"
            | "fieldset"
            | "figcaption"
            | "figure"
            | "footer"
            | "form"
            | "frame"
            | "frameset"
            | "h1"
            | "h2"
            | "h3"
            | "h4"
            | "h5"
            | "h6"
            | "head"
            | "header"
            | "hr"
            | "html"
            | "iframe"
            | "legend"
            | "li"
            | "link"
            | "main"
            | "menu"
            | "menuitem"
            | "nav"
            | "noframes"
            | "ol"
            | "optgroup"
            | "option"
            | "p"
            | "param"
            | "search"
            | "section"
            | "summary"
            | "table"
            | "tbody"
            | "td"
            | "tfoot"
            | "th"
            | "thead"
            | "title"
            | "tr"
            | "track"
            | "ul"
    ) {
        return Some(End::Blank);
    }
    if !interrupt && s[inline(s)?..].trim_matches([' ', '\t']).is_empty() {
        Some(End::Blank)
    } else {
        None
    }
}
impl End {
    pub fn finished(self, s: &str) -> bool {
        match self {
            Self::Blank => false,
            Self::Match(key) => s.contains(key),
            Self::Raw => ["</script>", "</style>", "</pre>", "</textarea>"]
                .iter()
                .any(|n| s.contains(n)),
        }
    }
}
pub(crate) fn inline(s: &str) -> Option<usize> {
    if let Some(stop) = special(s) {
        if s.starts_with("<!-->") {
            return Some(5);
        }
        if s.starts_with("<!--->") {
            return Some(6);
        }
        let a = if stop == "-->" {
            4
        } else if stop == "]]>" {
            9
        } else {
            2
        };
        return Some(s[a..].find(stop)? + a + stop.len());
    }
    let (name, close) = tag_name(s)?;
    let mut b = &s.as_bytes()[name.len() + 1 + close as usize..];
    loop {
        let mut space = false;
        while b.first()?.is_ascii_whitespace() {
            b = &b[1..];
            space = true
        }
        if b.starts_with(b">") {
            return Some(s.len() - b.len() + 1);
        }
        if close {
            return None;
        }
        if b.starts_with(b"/>") {
            return Some(s.len() - b.len() + 2);
        }
        if !space || !(b[0].is_ascii_alphabetic() || matches!(b[0], b'_' | b':')) {
            return None;
        }
        let ident = b
            .iter()
            .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b':' | b'.' | b'-'))
            .count();
        b = &b[ident..];
        let eq = b.iter().take_while(|c| c.is_ascii_whitespace()).count();
        if *b.get(eq)? != b'=' {
            continue;
        }
        b = &b[eq + 1..];
        while b.first()?.is_ascii_whitespace() {
            b = &b[1..]
        }
        if let q @ (b'\'' | b'"') = b[0] {
            b = &b[memchr::memchr(q, &b[1..])? + 2..]
        } else {
            let n = b
                .iter()
                .take_while(|c| {
                    !c.is_ascii_whitespace()
                        && !matches!(c, b'"' | b'\'' | b'`' | b'<' | b'>' | b'=')
                })
                .count();
            if n == 0 {
                return None;
            }
            b = &b[n..]
        }
    }
}
pub(crate) fn autolink(s: &str) -> Option<(usize, LinkType)> {
    let end = 1 + s[1..]
        .bytes()
        .position(|b| b <= 32 || matches!(b, b'<' | b'>'))?;
    if s.as_bytes()[end] != b'>' {
        return None;
    }
    let t = &s[1..end];
    if let Some((scheme, _)) = t.split_once(':')
        && (2..=32).contains(&scheme.len())
        && scheme.as_bytes()[0].is_ascii_alphabetic()
        && scheme
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'+' | b'-' | b'.'))
    {
        return Some((end + 1, LinkType::Autolink));
    }
    let (local, host) = t.split_once('@')?;
    if local.is_empty()
        || !local
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b".!#$%&'*+/=?^_`{|}~-".contains(&c))
    {
        return None;
    }
    if host.split('.').any(|label| {
        label.is_empty()
            || label.len() > 63
            || label.starts_with('-')
            || label.ends_with('-')
            || !label
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'-')
    }) {
        return None;
    }
    Some((end + 1, LinkType::Email))
}
