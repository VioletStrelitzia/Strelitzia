//! View preferences and opt-in local navigation state, separate from recovery drafts.
use super::*;
use serde::Serialize;
use std::io::{Read, Write};

const NAME: &str = "session-v1.toml";
const MARKDOWN_MODE: &str = "markdown-mode";
const MAX_BYTES: usize = 512 << 10;
const MAX_TABS: usize = 64;
const MAX_ROOTS: usize = 16;

#[derive(Default)]
pub(super) struct MarkdownPreference {
    saved: std::cell::OnceCell<Option<Mode>>,
    pub(super) selected: Option<Mode>,
}

impl MarkdownPreference {
    pub(super) fn apply(&self, place: &mut Place) {
        // Only the first Markdown view needs a state read. Keep old session modes until a choice is made.
        let mode = self.selected.or_else(|| {
            *self.saved.get_or_init(|| {
                let file = fs::File::open(ws::state_dir().join(MARKDOWN_MODE)).ok()?;
                let mut name = String::new();
                file.take(8).read_to_string(&mut name).ok()?;
                match name.as_str() {
                    "Reading" => Some(Mode::Reading),
                    "Live" => Some(Mode::Live),
                    _ => None,
                }
            })
        });
        if let Some(mode) = mode
            && place.mode != mode
        {
            place.x = 0.;
            place.mode = mode;
        }
    }
}

#[derive(Deserialize, Serialize)]
pub(super) struct Session {
    roots: Vec<PathBuf>,
    tabs: Vec<Tab>,
    active: Option<PathBuf>,
}

#[derive(Deserialize, Serialize)]
struct Tab {
    path: PathBuf,
    cursor: usize,
    anchor: usize,
    offset: f32,
    mode: String,
}

fn local(path: &Path) -> bool {
    path.is_absolute() && path.to_str().is_some_and(|s| !s.contains('\0'))
}

impl Session {
    pub(super) fn read(dir: &Path) -> Option<Self> {
        let file = fs::File::open(dir.join(NAME)).ok()?;
        let mut raw = String::new();
        file.take(MAX_BYTES as u64 + 1)
            .read_to_string(&mut raw)
            .ok()?;
        if raw.len() > MAX_BYTES {
            return None;
        }
        let mut session: Self = toml::from_str(&raw).ok()?;
        if session.tabs.len() > MAX_TABS || session.roots.len() > MAX_ROOTS {
            return None;
        }
        session.roots.retain(|p| local(p) && p.is_dir());
        let mut seen = HashSet::new();
        session.tabs.retain(|t| {
            local(&t.path)
                && t.path
                    .metadata()
                    .is_ok_and(|m| m.is_file() && !is_running_binary(&t.path, &m))
                && seen.insert(t.path.clone())
        });
        Some(session)
    }

    fn save(&self, dir: &Path) -> anyhow::Result<()> {
        let raw = toml::to_string(self)?;
        anyhow::ensure!(raw.len() <= MAX_BYTES, "Session too large");
        save_state(dir, NAME, &raw)
    }
}

fn save_state(dir: &Path, name: &str, raw: &str) -> anyhow::Result<()> {
    ws::private_dir(dir)?;
    let mut file = tempfile::NamedTempFile::new_in(dir)?;
    file.write_all(raw.as_bytes())?;
    file.as_file().sync_all()?;
    file.persist(dir.join(name))?;
    Ok(())
}

impl Violet {
    pub(super) fn remember_session(&self) {
        if let Some(mode) = self.markdown_mode.selected
            && let Err(err) = save_state(&ws::state_dir(), MARKDOWN_MODE, mode.name())
        {
            tracing::warn!(%err, "Failed to save Markdown mode");
        }
        if !self.config.restore_session || (self.roots.is_empty() && self.tabs.is_empty()) {
            return;
        }
        let roots = self
            .roots
            .iter()
            .filter(|p| local(p))
            .take(MAX_ROOTS)
            .cloned()
            .collect();
        let active = self
            .panes
            .get(self.active)
            .map(|p| &p.path)
            .filter(|p| local(p));
        let mut tabs = Vec::new();
        for path in self
            .tabs
            .iter()
            .filter(|p| local(p) && self.preview.as_ref() != Some(p))
        {
            if tabs.len() == MAX_TABS {
                if active != Some(path) {
                    continue;
                }
                tabs.pop();
            }
            let pane = self
                .panes
                .get(self.active)
                .filter(|p| p.path == *path)
                .or_else(|| self.panes.iter().find(|p| p.path == *path));
            let saved = self.places.get(path);
            let (cursor, anchor, offset, mode) = if let Some(p) = pane {
                (p.cursor(), p.view.anchor, p.view.offset, p.mode)
            } else if let Some(p) = saved {
                (
                    p.sel.last().map_or(0, |s| s.head),
                    p.anchor,
                    p.offset,
                    p.mode,
                )
            } else {
                (0, 0, 0., Mode::Source)
            };
            // Paged views use offsets relative to a sliding window, not to the file.
            let paged = self.docs.get(path).is_some_and(|d| d.pages.is_some());
            tabs.push(Tab {
                path: path.clone(),
                cursor: if paged { 0 } else { cursor },
                anchor: if paged { 0 } else { anchor },
                offset: if paged { 0. } else { offset },
                mode: mode.name().into(),
            });
        }
        let active = active
            .filter(|p| tabs.iter().any(|t| t.path == **p))
            .cloned();
        if let Err(err) = (Session {
            roots,
            tabs,
            active,
        })
        .save(&ws::state_dir())
        {
            tracing::warn!(%err, "Failed to save session");
        }
    }

    pub(super) fn resume_session(&mut self, session: Option<Session>) {
        // A user-initiated open while the state file was being read takes precedence.
        if self.open_id != 0 || !self.roots.is_empty() {
            if self.roots.is_empty()
                && let Some(root) = default_root()
            {
                self.add_root(root);
            }
            return;
        }
        let mut active = None;
        if let Some(session) = session {
            for root in session.roots {
                self.add_resolved_root(root);
            }
            for tab in session.tabs {
                if self.tabs.contains(&tab.path) {
                    continue;
                }
                let mut place = Place::new(
                    tab.path.clone(),
                    markdown(&tab.path),
                    self.width,
                    &self.config,
                );
                place.mode = match tab.mode.as_str() {
                    "Reading" => Mode::Reading,
                    "Live" => Mode::Live,
                    _ => Mode::Source,
                };
                place.sel[0] = Selection::at(tab.cursor);
                place.anchor = tab.anchor;
                if tab.offset.is_finite() {
                    place.offset = tab.offset.clamp(-8192., 8192.);
                }
                if session.active.as_ref() == Some(&tab.path) {
                    active = Some(tab.path.clone());
                }
                self.places.insert(tab.path.clone(), place);
                self.tabs.push(tab.path);
            }
        }
        if self.roots.is_empty()
            && let Some(root) = default_root()
        {
            self.add_root(root);
        }
        if self.panes.is_empty()
            && let Some(p) = active.or_else(|| self.tabs.first().cloned())
        {
            self.open_resolved(p, None, false, false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn session_filters_invalid_paths_and_bounds_reads() -> anyhow::Result<()> {
        let temp = tempfile::tempdir()?;
        let dir = temp.path();
        let path = dir.join("本地.md");
        fs::write(&path, "a")?;
        let tabs = [
            path.clone(),
            path.clone(),
            std::env::current_exe()?,
            dir.join("gone"),
            "ssh://fixture/test".into(),
        ]
        .into_iter()
        .map(|path| Tab {
            path,
            cursor: 1,
            anchor: 0,
            offset: 0.,
            mode: "Live".into(),
        })
        .collect();
        Session {
            roots: vec![dir.into()],
            tabs,
            active: Some(path.clone()),
        }
        .save(dir)?;
        let saved = Session::read(dir).unwrap();
        assert_eq!(saved.tabs.len(), 1);
        assert_eq!(saved.tabs[0].path, path);
        fs::File::create(dir.join(NAME))?.set_len(MAX_BYTES as u64 + 1)?;
        assert!(Session::read(dir).is_none());
        Ok(())
    }
}
