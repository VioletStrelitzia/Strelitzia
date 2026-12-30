//! A small, declarative projection language. All paths are relative to a
//! record or to one of its parts. No expression evaluation or external calls.
use super::Role;
use serde::Deserialize;
use std::collections::BTreeMap;
use violet_core::{Rope, boundary};

#[derive(Debug, Deserialize, serde::Serialize, Hash)]
#[serde(deny_unknown_fields)]
pub struct Schema {
    pub title: String,
    /// A client envelope can contain a complete copy of another protocol.
    #[serde(default)]
    pub priority: i8,
    pub match_field: Option<String>,
    #[serde(default)]
    pub match_keys: Vec<String>,
    #[serde(default)]
    pub match_values: Vec<String>,
    pub records: Vec<String>,
    pub role: Vec<String>,
    #[serde(default)]
    pub time: Vec<String>,
    #[serde(default)]
    pub name: Vec<String>,
    #[serde(default)]
    pub link: Vec<String>,
    #[serde(default)]
    pub aliases: BTreeMap<String, Role>,
    pub parts: Vec<Part>,
}

#[derive(Debug, Deserialize, serde::Serialize, Hash)]
#[serde(deny_unknown_fields)]
pub struct Part {
    pub path: String,
    pub kind: Option<Role>,
    #[serde(default)]
    pub role: Vec<String>,
    pub body: Vec<String>,
    #[serde(default)]
    pub name: Vec<String>,
    #[serde(default)]
    pub link: Vec<String>,
    /// Optional discriminator for records with a shared payload key.
    pub when: Option<String>,
    #[serde(default)]
    pub values: Vec<String>,
    /// Stop after this part produced an entry, e.g. for fallback text fields.
    #[serde(default)]
    pub stop: bool,
    /// Keep only a contiguous suffix of matching messages in a history.
    #[serde(default)]
    pub tail_roles: Vec<Role>,
    #[serde(default)]
    pub skip_empty: bool,
}

impl Schema {
    pub fn identity(&self) -> u64 {
        use std::hash::{DefaultHasher, Hash, Hasher};
        let mut hasher = DefaultHasher::new();
        self.hash(&mut hasher);
        hasher.finish()
    }
    pub fn validate(&self) -> Result<(), &'static str> {
        fn paths(values: &[String]) -> bool {
            values.len() <= 16
                && values.iter().all(|p| {
                    p.len() <= 128
                        && (p == "$"
                            || (p.split('.').count() <= 8
                                && p.split('.').all(|field| {
                                    !field.is_empty() && !field.contains(['\n', '\r', '\0'])
                                })))
                })
        }
        if self.title.trim().is_empty()
            || self.title.len() > 96
            || self.title.contains(['\r', '\n', '\0'])
            || self.records.is_empty()
            || self.parts.is_empty()
            || self.parts.len() > 24
            || self.aliases.len() > 64
            || self.match_keys.len() > 16
            || self.match_field.as_ref().is_some_and(|key| {
                key.is_empty() || key.len() > 128 || self.match_values.is_empty()
            })
            || self.match_values.len() > 32
            || self
                .match_keys
                .iter()
                .chain(&self.match_values)
                .any(|s| s.is_empty() || s.len() > 128)
            || [
                &self.records,
                &self.role,
                &self.name,
                &self.link,
                &self.time,
            ]
            .iter()
            .any(|v| !paths(v))
        {
            return Err("Invalid trajectory schema or field path");
        }
        for p in &self.parts {
            if !paths(std::slice::from_ref(&p.path))
                || p.tail_roles.len() > 8
                || (!p.tail_roles.is_empty() && (p.role.is_empty() || p.kind.is_some()))
                || p.body.is_empty()
                || [&p.role, &p.name, &p.link, &p.body]
                    .iter()
                    .any(|v| !paths(v))
                || p.when
                    .as_ref()
                    .is_some_and(|s| !paths(std::slice::from_ref(s)))
                || p.when.is_some() == p.values.is_empty()
                || p.values.len() > 32
            {
                return Err("Invalid trajectory part or condition");
            }
        }
        Ok(())
    }

    /// Some clients serialize the discriminator after a very large request.
    /// Keep the probe bounded even for a multi-MiB first JSONL line.
    pub fn probe(text: &Rope) -> String {
        let end = boundary(text, text.len_bytes().min(16 << 10));
        let mut probe = text.byte_slice(..end).to_string();
        if end < text.len_bytes() && !probe.contains('\n') {
            // Ropey also counts Unicode separators inside valid strings.
            // Never let one before the probe end produce a reversed slice.
            let first = text.byte_to_line(end);
            let last = (first + 1..=text.len_lines())
                .take(8)
                .map(|n| text.line_to_byte(n))
                .find(|&at| at == text.len_bytes() || text.get_byte(at - 1) == Some(b'\n'))
                .unwrap_or(end);
            let tail = boundary(text, last.saturating_sub(4096)).max(end);
            if tail != end {
                probe.push('\n');
            }
            for s in text.byte_slice(tail..last).chunks() {
                probe.push_str(s);
            }
        }
        probe
    }

    /// First match wins for equal priorities. Callers can give user mappings
    /// precedence by trying those separately before the built-in catalog.
    pub fn detect<'a, T>(probe: &str, choices: impl Iterator<Item = (T, &'a Self)>) -> Option<T> {
        let mut selected = None;
        let mut rank = None;
        for (key, schema) in choices {
            if rank.is_none_or(|r| schema.priority > r) && schema.matches(probe) {
                selected = Some(key);
                rank = Some(schema.priority);
            }
        }
        selected
    }

    /// This is only a routing hint. The JSON reader verifies all syntax and
    /// field positions before any structured editing becomes available.
    pub fn matches(&self, prefix: &str) -> bool {
        !self.match_keys.is_empty()
            && self.match_keys.iter().all(|k| {
                let key = format!("\"{k}\"");
                prefix
                    .match_indices(&key)
                    .any(|(i, _)| prefix[i + key.len()..].trim_start().starts_with(':'))
            })
            && match &self.match_field {
                Some(field) => {
                    let marker = format!("\"{field}\"");
                    prefix.match_indices(&marker).any(|(at, _)| {
                        let Some(rest) = prefix[at + marker.len()..].trim_start().strip_prefix(':')
                        else {
                            return false;
                        };
                        let Some(value) = rest.trim_start().strip_prefix('"') else {
                            return false;
                        };
                        self.match_values
                            .iter()
                            .any(|v| value.strip_prefix(v).is_some_and(|s| s.starts_with('"')))
                    })
                }
                None => {
                    self.match_values.is_empty()
                        || self
                            .match_values
                            .iter()
                            .any(|v| prefix.contains(&format!("\"{v}\"")))
                }
            }
    }

    #[cfg(feature = "trajectory")]
    pub(super) fn classify(&self, s: &str) -> Option<Role> {
        self.aliases.get(s).copied().or_else(|| Role::known(s))
    }
}
