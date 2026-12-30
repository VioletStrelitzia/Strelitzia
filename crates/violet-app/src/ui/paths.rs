//! Keep paths recognisable even when two workspaces use the same layout.
use super::*;

fn shortened(s: &str, limit: usize) -> String {
    if s.chars().count() <= limit {
        return s.to_owned();
    }
    let n = (limit.saturating_sub(1)) / 2;
    let tail = s.chars().rev().take(n).collect::<Vec<_>>();
    format!(
        "{}…{}",
        s.chars().take(n).collect::<String>(),
        tail.into_iter().rev().collect::<String>()
    )
}

/// Only look at peers with the same basename. Skip a repeated suffix such as
/// `src/lib.rs` to show the differing project, even in a narrow tab.
fn disambiguate<'a>(path: &Path, peers: impl Iterator<Item = &'a PathBuf>) -> Option<String> {
    let mut labels = Vec::new();
    for other in peers.filter(|p| p.as_path() != path && p.file_name() == path.file_name()) {
        let label = if ws::host(path) != ws::host(other) {
            ws::host(path).unwrap_or("Local").to_owned()
        } else {
            let mut a = path.parent().into_iter().flat_map(Path::components).rev();
            let mut b = other
                .parent()
                .into_iter()
                .flat_map(|p| p.components())
                .rev();
            loop {
                let x = a.next();
                let y = b.next();
                if x != y || x.is_none() {
                    break x.map_or_else(
                        || "/".to_owned(),
                        |c| c.as_os_str().to_string_lossy().into_owned(),
                    );
                }
            }
        };
        if !labels.contains(&label) {
            labels.push(label);
        }
    }
    (!labels.is_empty()).then(|| shortened(&labels.join(" · "), 18))
}
impl Violet {
    pub(super) fn tab_context(&self, path: &Path) -> Option<String> {
        if untitled(path) {
            return None;
        }
        disambiguate(path, self.tabs.iter()).map(|text| shortened(&text, 10))
    }
    pub(super) fn root_label(&self, path: &Path) -> String {
        if let Some(host) = ws::host(path) {
            let address = ws::display_path(path);
            let dir = address
                .strip_prefix("ssh://")
                .and_then(|s| s.strip_prefix(host))
                .unwrap_or("/");
            return format!("{host}  ·  {dir}");
        }
        let name = filename(path);
        if let Some(label) = disambiguate(path, self.roots.iter().chain(self.repos.keys())) {
            format!("{name}  ·  {label}")
        } else {
            name
        }
    }
    pub(super) fn relative_title(&self, path: &Path, trail: bool) -> String {
        if untitled(path) {
            return self.tab_title(path);
        }
        let Some(root) = self
            .roots
            .iter()
            .filter(|p| path.starts_with(p))
            .max_by_key(|p| p.as_os_str().len())
        else {
            if !trail || ws::remote(path) {
                return ws::display_path(path);
            }
            return self.tab_title(path);
        };
        let rest = path
            .strip_prefix(root)
            .unwrap_or(path)
            .to_string_lossy()
            .replace(std::path::MAIN_SEPARATOR, "/");
        let tag = if let Some(host) = ws::host(path) {
            Some(host.to_owned())
        } else if self.roots.len() > 1 {
            Some(disambiguate(root, self.roots.iter()).unwrap_or_else(|| filename(root)))
        } else {
            None
        };
        let sep = if trail { "  /  " } else { " / " };
        let tail = rest.replace('/', sep);
        tag.map_or_else(|| tail.clone(), |tag| format!("{tag}{sep}{tail}"))
    }
    /// Clip the common prefix first, preserving the nearest directory.
    pub(super) fn parent_label(&self, path: &Path, limit: usize) -> String {
        let Some(parent) = path.parent() else {
            return String::new();
        };
        let mut names = parent
            .components()
            .rev()
            .take(3)
            .filter_map(|c| match c {
                std::path::Component::Normal(name) => Some(name.to_string_lossy().into_owned()),
                std::path::Component::Prefix(prefix) => {
                    Some(prefix.as_os_str().to_string_lossy().into_owned())
                }
                _ => None,
            })
            .collect::<Vec<_>>();
        names.reverse();
        let long = if ws::remote(path) {
            ws::display_path(parent)
        } else {
            parent.display().to_string()
        };
        if long.chars().count() <= limit {
            return long;
        }
        let mut result = String::new();
        for name in names.iter().rev() {
            let next = if result.is_empty() {
                name.to_owned()
            } else {
                format!("{name}/{}", result)
            };
            if !result.is_empty() && next.chars().count() > limit.saturating_sub(2) {
                break;
            }
            result = next;
        }
        let clipped = if result.chars().count() > limit {
            let n = limit.saturating_sub(4) / 2;
            format!(
                "{}…{}",
                result.chars().take(n).collect::<String>(),
                result
                    .chars()
                    .skip(result.chars().count() - n)
                    .collect::<String>()
            )
        } else {
            result
        };
        format!("…/{clipped}")
    }
    pub(crate) fn tab_title(&self, path: &Path) -> String {
        if untitled(path)
            && let Some(name) = self.docs.get(path).and_then(|d| d.suggestion)
        {
            if self.tabs.iter().any(|p| {
                p != path
                    && untitled(p)
                    && self.docs.get(p).is_some_and(|d| d.suggestion == Some(name))
            }) {
                return format!(
                    "{}  ·  {}",
                    name,
                    filename(path).trim_start_matches("Untitled ")
                );
            }
            return name.to_owned();
        }
        if self.chinese() && untitled(path) {
            return filename(path).replacen("Untitled", "未命名", 1);
        }
        filename(path)
    }
}
