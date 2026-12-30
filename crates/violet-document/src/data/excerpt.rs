//! Keep the correspondence between source bytes and the short text the
//! grid displays, including a doubled quote or a CRLF represented by one glyph.
use super::*;

pub struct Excerpt {
    pub text: String,
    pub highlight: Range<usize>,
}

pub fn matched_text(
    source: &Rope,
    field: Range<usize>,
    hit: &Range<usize>,
    csv: bool,
) -> Option<Excerpt> {
    let from = field.start.max(hit.start);
    let to = field.end.min(hit.end);
    if from >= to || source.get_byte_slice(from..to).is_none() {
        return None;
    }
    let quoted = csv
        && field.len() >= 2
        && source.byte(field.start) == b'"'
        && source.byte(field.end - 1) == b'"';
    let body = field.start + usize::from(quoted)..field.end - usize::from(quoted);
    let low = body.start.max(from);
    let high = body.end.min(to);
    if low >= high {
        return None;
    }
    let start = source
        .char_to_byte(source.byte_to_char(low).saturating_sub(12))
        .max(body.start);
    let mut parts = source.byte_slice(start..body.end).chars().peekable();
    let mut text = if start > body.start {
        "…".to_owned()
    } else {
        String::new()
    };
    let mut marked = None;
    let mut end = 0;
    let mut at = start;
    // At most 128 display characters even if an entire multi-MiB cell matched.
    for _ in 0..128 {
        let Some(c) = parts.next() else { break };
        let a = at;
        at += c.len_utf8();
        let glyph = match c {
            '\r' if parts.peek() == Some(&'\n') => {
                parts.next();
                at += 1;
                '↵'
            }
            '"' if quoted && parts.peek() == Some(&'"') => {
                parts.next();
                at += 1;
                '"'
            }
            '\r' | '\n' => '↵',
            '\t' => '⇥',
            other => other,
        };
        let pos = text.len();
        text.push(glyph);
        if at > low && a < high {
            marked.get_or_insert(pos);
            end = text.len()
        }
    }
    if at < body.end {
        text.push('…')
    }
    Some(Excerpt {
        text,
        highlight: marked?..end,
    })
}

#[test]
fn bounded_unicode_fragment_matches_escaped_and_wrapped_fields() {
    let raw = format!("\"{}😀\"\"换\r\n行abc\"", "前".repeat(800));
    let text = Rope::from_str(&raw);
    let at = raw.find('😀').unwrap();
    let end = raw.find("abc").unwrap();
    let item = matched_text(&text, 0..raw.len(), &(at..end), true).unwrap();
    assert_eq!(&item.text[item.highlight], "😀\"换↵行");
    assert!(item.text.starts_with('…'));
    assert!(matched_text(&text, 0..raw.len(), &(0..1), true).is_none());
    assert!(matched_text(&text, 0..raw.len(), &(at + 1..end), true).is_none());
}
