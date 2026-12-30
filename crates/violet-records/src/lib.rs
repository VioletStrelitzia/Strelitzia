//! Shared typed JSON directory and trajectory fields. All positions use
//! validated byte ranges in the source. No windowing or renderer dependency.
use serde::Deserialize;
use std::{borrow::Cow, ops::Range};
use violet_core::Rope;
pub mod abi;
#[cfg(feature = "trajectory")]
pub mod mapping;
mod schema;
pub use schema::{Part, Schema};
const NONE: u32 = u32::MAX;
#[cfg(feature = "trajectory")]
pub fn bundled_schemas() -> Option<&'static str> {
    Some(include_str!("../../../assets/trajectories.toml"))
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Issue {
    Empty,
    Invalid(usize),
    Limit,
    Cancelled,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Kind {
    Map,
    List,
    String,
    Number,
    Boolean,
    Null,
    Date,
    Source,
}
impl Kind {
    pub fn group(self) -> bool {
        matches!(self, Self::List | Self::Map)
    }
    pub fn editable(self) -> bool {
        !self.group() && self != Self::Source
    }
}

#[derive(Debug)]
#[repr(C)]
pub struct Entry {
    // When there is no key, key_start is NONE and key_end carries the ordinal.
    pub key_start: u32,
    pub key_end: u32,
    pub start: u32,
    pub end: u32,
    pub parent: u32,
    pub next: u32,
    pub children: u32,
    pub depth: u8,
    pub kind: Kind,
}
impl Entry {
    pub fn key(&self) -> Option<Range<usize>> {
        (self.key_start != NONE).then_some(self.key_start as usize..self.key_end as usize)
    }
    pub fn ordinal(&self) -> u32 {
        self.key_end
    }
    pub fn range(&self) -> Range<usize> {
        self.start as usize..self.end as usize
    }
    pub fn parent(&self) -> Option<usize> {
        (self.parent != NONE).then_some(self.parent as usize)
    }
    pub fn first_byte(&self) -> usize {
        self.key_start.min(self.start) as usize
    }
}

pub const EDIT_LIMIT: usize = 256 << 10;
pub const MAX_EVENTS: usize = 131_072;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Hash, serde::Serialize)]
#[repr(u8)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    System,
    User,
    Assistant,
    Reasoning,
    Call,
    Result,
    Error,
    Event,
}
impl Role {
    #[cfg(feature = "trajectory")]
    fn known(s: &str) -> Option<Self> {
        Some(match s {
            "system" | "developer" | "instruction" => Self::System,
            "user" | "human" | "user_message" | "prompt" => Self::User,
            "assistant" | "agent" | "model" | "ai" | "gpt" | "agent_message" => Self::Assistant,
            "thinking" | "reasoning" | "agent_reasoning" | "reasoning_text" | "summary_text" => {
                Self::Reasoning
            }
            "call" | "tool_call" | "tool_use" | "function_call" | "custom_tool_call"
            | "server_tool_use" => Self::Call,
            "tool"
            | "function"
            | "result"
            | "tool_result"
            | "observation"
            | "function_call_output"
            | "custom_tool_call_output" => Self::Result,
            "error" | "failure" => Self::Error,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[repr(C)]
pub struct Span {
    pub a: u32,
    pub b: u32,
}

impl Span {
    pub fn range(self) -> Range<usize> {
        self.a as usize..self.b as usize
    }
    pub fn read<'a>(self, text: &'a Rope, max: usize) -> Option<Cow<'a, str>> {
        if self.b == 0 || self.range().len() > max {
            return None;
        }
        let raw = Cow::from(text.get_byte_slice(self.range())?);
        if !raw.starts_with('"') {
            return Some(raw);
        }
        if let Cow::Borrowed(s) = raw
            && !s.contains('\\')
        {
            return serde_json::from_str::<&str>(s).ok().map(Cow::Borrowed);
        }
        serde_json::from_str::<String>(&raw).ok().map(Cow::Owned)
    }
    fn label(self, text: &Rope, max: usize) -> Option<String> {
        self.read(text, max).map(Cow::into_owned)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    pub role: Role,
    pub turn: u32,
    pub record: u32,
    pub pair: Option<u32>,
    pub kind: Kind,
    pub start: u32,
    pub body: Span,
    pub name: Span,
    pub link: Span,
    pub time: Span,
    pub single_line: bool,
    pub fallback: bool,
}

impl Event {
    pub fn range(&self) -> Range<usize> {
        self.body.range()
    }
    pub fn name(&self, t: &Rope) -> Option<String> {
        self.name.label(t, 512)
    }
    pub fn id(&self, t: &Rope) -> Option<String> {
        self.link.label(t, 512)
    }
    pub fn time(&self, t: &Rope) -> Option<String> {
        self.time.label(t, 128)
    }

    pub fn preview(&self, t: &Rope, count: usize) -> String {
        self.excerpt(t, count, false)
    }

    /// A detail preview preserves the tool's line breaks. It must not
    /// materialise multi-megabyte image data just to show the first page.
    pub fn detail_preview(&self, t: &Rope) -> String {
        self.excerpt(t, 4096, true)
    }

    /// Up to 12 ASCII bytes may need removing when a prefix ends within a
    /// surrogate escape. The result is only for display, never for editing.
    fn excerpt(&self, t: &Rope, count: usize, multiline: bool) -> String {
        let raw = t.byte_slice(self.range());
        let limit = count.saturating_mul(2).saturating_add(12);
        let truncated = raw.len_chars() > limit;
        let head: Cow<'_, str> = if truncated { raw.slice(..limit) } else { raw }.into();
        let value = if self.kind == Kind::String {
            if !truncated {
                if let Some(s) = head.strip_prefix('"').and_then(|v| v.strip_suffix('"'))
                    && !s.contains('\\')
                {
                    return Self::clip(s, count, multiline, false);
                }
                serde_json::from_str::<String>(&head)
                    .map(Cow::Owned)
                    .unwrap_or(head)
            } else {
                let mut head = head.into_owned();
                let mut decoded = None;
                for _ in 0..=12 {
                    head.push('"');
                    decoded = serde_json::from_str::<String>(&head).ok();
                    if decoded.is_some() {
                        break;
                    }
                    head.pop();
                    head.pop();
                }
                Cow::Owned(decoded.unwrap_or(head))
            }
        } else {
            head
        };
        Self::clip(&value, count, multiline, truncated)
    }
    fn clip(value: &str, count: usize, multiline: bool, truncated: bool) -> String {
        let mut s = String::with_capacity(value.len().min(count.saturating_mul(3)));
        let mut chars = value.chars();
        for c in chars.by_ref().take(count) {
            s.push(
                if c.is_control() && !(multiline && matches!(c, '\n' | '\r' | '\t')) {
                    ' '
                } else {
                    c
                },
            );
        }
        if multiline
            && truncated
            && let Some(at) = s.find(";base64,")
        {
            s.truncate(at + ";base64,".len());
        }
        if truncated || !chars.as_str().is_empty() {
            s.push('…')
        }
        s
    }
    pub fn value(&self, t: &Rope) -> Option<String> {
        let raw: Cow<'_, str> = t.get_byte_slice(self.range())?.into();
        if self.kind == Kind::String {
            serde_json::from_str(&raw).ok()
        } else {
            Some(raw.into_owned())
        }
    }
    pub fn editable(&self, t: &Rope) -> Option<String> {
        if self.fallback || self.range().len() > EDIT_LIMIT {
            return None;
        }
        self.value(t)
    }
    pub fn replacement(&self, t: &Rope, input: &str) -> Option<String> {
        if input.len() > EDIT_LIMIT {
            return None;
        }
        if self.editable(t)? == input {
            return Some(t.byte_slice(self.range()).to_string());
        }
        let new = match self.kind {
            Kind::String => serde_json::to_string(input).ok()?,
            Kind::List | Kind::Map => {
                if self.single_line && input.contains(['\n', '\r']) {
                    return None;
                }
                let open = if self.kind == Kind::List { '[' } else { '{' };
                if !input.trim_start().starts_with(open) {
                    return None;
                }
                serde_json::from_str::<serde::de::IgnoredAny>(input).ok()?;
                input.to_owned()
            }
            _ => return None,
        };
        (new.len() <= EDIT_LIMIT).then_some(new)
    }
}

impl Span {
    pub fn rebase(&mut self, offset: u32) {
        if self.b != 0 {
            self.a += offset;
            self.b += offset;
        }
    }
}

impl Span {
    fn adjust(&mut self, end: u32, delta: i32) -> Option<()> {
        if self.a >= end {
            self.a = self.a.checked_add_signed(delta)?
        }
        if self.b >= end {
            self.b = self.b.checked_add_signed(delta)?
        }
        Some(())
    }
}

impl Event {
    pub fn shift(&mut self, end: u32, delta: i32) -> Option<()> {
        if self.start >= end {
            self.start = self.start.checked_add_signed(delta)?
        }
        self.body.adjust(end, delta)?;
        self.name.adjust(end, delta)?;
        self.link.adjust(end, delta)?;
        self.time.adjust(end, delta)
    }

    pub fn matches_local(&self, local: &Self, offset: u32, edited: Span, delta: i32) -> Option<()> {
        let mut shifted = self.clone();
        shifted.shift(edited.b, delta)?;
        if self.fallback != local.fallback
            || self.kind != local.kind
            || self.role != local.role
            || shifted.start != local.start.checked_add(offset)?
            || shifted.body.a != local.body.a.checked_add(offset)?
            || shifted.body.b != local.body.b.checked_add(offset)?
        {
            return None;
        }
        for (field, moved, relative) in [
            (self.link, shifted.link, local.link),
            (self.name, shifted.name, local.name),
            (self.time, shifted.time, local.time),
        ] {
            // A result can inherit a name from a call on an earlier line.
            if field.b != 0 && field.b <= offset && relative.b == 0 {
                continue;
            }
            if field.a < edited.b && field.b > edited.a {
                return None;
            }
            let base = if relative.b == 0 { 0 } else { offset };
            if moved.a != relative.a.checked_add(base)?
                || moved.b != relative.b.checked_add(base)?
            {
                return None;
            }
        }
        Some(())
    }
}
