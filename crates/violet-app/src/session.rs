//! View preferences and opt-in local navigation state, separate from recovery drafts.
use super::*;
use serde::Serialize;
use std::io::{Read, Write};

const NAME: &str = "session-v1.toml";
const MARKDOWN_MODE: &str = "markdown-mode";
const RECENT: &str = "recent-workspaces-v1.json";
const MAX_BYTES: usize = 512 << 10;
const MAX_TABS: usize = 256;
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
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    paused: Vec<PathBuf>,
    tabs: Vec<Tab>,
    active: Option<PathBuf>,
    #[serde(default)]
    split: Option<Split>,
    #[serde(default)]
    recent: Vec<PathBuf>,
}
#[derive(Deserialize, Serialize)]
struct Split {
    other: Tab,
    focus: usize,
    ratio: f32,
}
#[derive(Default)]
pub(super) struct Navigation {
    pub strip: ui::TabStrip,
    pub gutter: Option<compare::Gutter>,
    pub pins: HashSet<PathBuf>,
    pub closed: Vec<PathBuf>,
    pub closing: std::collections::VecDeque<(PathBuf, Option<u64>)>,
    pub recent_roots: Vec<PathBuf>,
    pub paused: ws::PausedFolders,
    pub removed_root: bool,
    pub resuming: HashSet<PathBuf>,
    pending: Option<(u64, Split)>,
}
impl Navigation {
    pub fn load_recent(&mut self) {
        let Ok(f) = fs::File::open(ws::state_dir().join(RECENT)) else {
            return;
        };
        if let Ok(roots) = serde_json::from_reader::<_, Vec<PathBuf>>(f.take(MAX_BYTES as u64)) {
            self.recent_roots = roots
                .into_iter()
                .filter(|path| local(path))
                .take(MAX_ROOTS)
                .collect();
        }
    }
    pub fn save_recent(&self) -> anyhow::Result<()> {
        let json = serde_json::to_string(&self.recent_roots)?;
        anyhow::ensure!(json.len() <= MAX_BYTES, "Recent folders list too long");
        save_state(&ws::state_dir(), RECENT, &json)
    }
    pub fn track(&mut self, p: &Path) {
        if !local(p) {
            return;
        }
        self.recent_roots.retain(|item| item != p);
        self.recent_roots.insert(0, p.into());
        self.recent_roots.truncate(MAX_ROOTS);
    }
}

#[derive(Deserialize, Serialize)]
struct Tab {
    path: PathBuf,
    cursor: usize,
    anchor: usize,
    offset: f32,
    mode: String,
    #[serde(default)]
    pinned: bool,
    #[serde(default)]
    wrap: Option<bool>,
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
        // A sleeping mount may be offline. Keep its registered path and tab
        // placeholders without probing the mount until an explicit resume.
        session.paused.truncate(MAX_ROOTS);
        session
            .paused
            .retain(|p| local(p) && session.roots.contains(p));
        let paused = ws::PausedFolders::new(session.paused.clone());
        session
            .roots
            .retain(|p| local(p) && (paused.blocks(p) || p.is_dir()));
        let mut seen = HashSet::new();
        session.tabs.retain(|t| {
            local(&t.path)
                && (paused.blocks(&t.path)
                    || t.path
                        .metadata()
                        .is_ok_and(|m| m.is_file() && !is_running_binary(&t.path, &m)))
                && seen.insert(t.path.clone())
        });
        session.recent.truncate(MAX_ROOTS);
        session
            .recent
            .retain(|p| local(p) && (paused.blocks(p) || p.is_dir()));
        session.active = session.active.filter(|p| !paused.blocks(p));
        session.split = session.split.filter(|s| {
            s.focus <= 1
                && s.ratio.is_finite()
                && s.other.offset.is_finite()
                && !paused.blocks(&s.other.path)
                && seen.contains(&s.other.path)
                && session.active.as_ref().is_some_and(|p| seen.contains(p))
        });
        Some(session)
    }

    pub(crate) fn paused_path(&self, path: &Path) -> bool {
        self.paused.iter().any(|root| path.starts_with(root))
    }

    fn save(&self, dir: &Path) -> anyhow::Result<()> {
        let raw = toml::to_string(self)?;
        anyhow::ensure!(raw.len() <= MAX_BYTES, "Session too large");
        save_state(dir, NAME, &raw)
    }
}

pub(super) fn save_state(dir: &Path, name: &str, raw: &str) -> anyhow::Result<()> {
    ws::private_dir(dir)?;
    let mut file = tempfile::NamedTempFile::new_in(dir)?;
    file.write_all(raw.as_bytes())?;
    file.as_file().sync_all()?;
    file.persist(dir.join(name))?;
    Ok(())
}

impl Violet {
    pub(super) fn remember_session(&self) {
        for path in self.docs.keys() {
            self.save_reading_position(path);
        }
        if let Err(err) = self.navigation.save_recent() {
            tracing::warn!(%err,"Cannot save recent folders")
        }
        if let Some(mode) = self.markdown_mode.selected
            && let Err(err) = save_state(&ws::state_dir(), MARKDOWN_MODE, mode.name())
        {
            tracing::warn!(%err, "Failed to save Markdown mode");
        }
        // Quitting before asynchronous restore finishes must not replace a
        // valid session with an empty one. Explicitly removing the last root
        // is different: its paused entry should not reappear on next launch.
        if !self.config.restore_session
            || (self.roots.is_empty() && self.tabs.is_empty() && !self.navigation.removed_root)
        {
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
                pinned: self.navigation.pins.contains(path),
                wrap: pane.map(|p| p.view.wrap).or_else(|| saved.map(|s| s.wrap)),
            });
        }
        let active = active
            .filter(|p| tabs.iter().any(|t| t.path == **p))
            .cloned();
        let split = if self.panes.len() == 2 && active.is_some() {
            let pane = &self.panes[1 - self.active];
            tabs.iter().any(|t| t.path == pane.path).then(|| Split {
                focus: self.active,
                ratio: self.split,
                other: Tab {
                    path: pane.path.clone(),
                    cursor: pane.cursor(),
                    anchor: pane.view.anchor,
                    offset: pane.view.offset,
                    mode: pane.mode.name().into(),
                    pinned: self.navigation.pins.contains(&pane.path),
                    wrap: Some(pane.view.wrap),
                },
            })
        } else {
            None
        };
        if let Err(err) = (Session {
            paused: self.navigation.paused.paths().to_vec(),
            split,
            recent: self.navigation.recent_roots.clone(),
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
            if !ws::state_dir().join(RECENT).exists() {
                self.navigation.recent_roots = session.recent;
            }
            self.navigation.pending = session.split.map(|s| (self.open_id + 1, s));
            self.navigation.paused = ws::PausedFolders::new(session.paused);
            for root in session.roots {
                if self.navigation.paused.blocks(&root) {
                    if !self.roots.contains(&root) {
                        self.roots.push(root);
                    }
                } else {
                    self.add_resolved_root(root);
                }
            }
            self.tree.rebuild(&self.roots, &self.dirs);
            for tab in session.tabs {
                if self.tabs.contains(&tab.path) {
                    continue;
                }
                let mut place = initial_place(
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
                if tab.pinned {
                    self.navigation.pins.insert(tab.path.clone());
                }
                if let Some(wrap) = tab.wrap {
                    place.wrap = wrap;
                }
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
        if self.roots.is_empty() && self.tabs.is_empty() {
            self.docks.open = false;
        }
        if self.panes.is_empty()
            && let Some(p) = active.or_else(|| {
                self.tabs
                    .iter()
                    .find(|p| !self.navigation.paused.blocks(p))
                    .cloned()
            })
        {
            self.open_resolved(p, None, false, false);
        }
    }
}

impl Violet {
    pub(super) fn pin_tab(&mut self, path: PathBuf) {
        if !self.tabs.contains(&path) {
            return;
        }
        if !self.navigation.pins.remove(&path) {
            self.navigation.pins.insert(path.clone());
            if self.preview.as_ref() == Some(&path) {
                self.preview = None
            }
        }
        self.tabs.sort_by_key(|p| !self.navigation.pins.contains(p));
    }
    pub(super) fn reopen_closed(&mut self) {
        while !self.navigation.closed.is_empty() {
            let path = self.navigation.closed.remove(0);
            if self.prompt_resume(&path) {
                self.navigation.closed.insert(0, path);
                return;
            }
            if !self.tabs.contains(&path) && path.is_file() {
                self.open_resolved(path, None, false, false);
                return;
            }
        }
        self.message = "No closed files".into();
    }
    pub(super) fn restore_split(&mut self, id: u64) {
        let Some((expected, split)) = self.navigation.pending.take() else {
            return;
        };
        if expected != id
            || id != self.open_id
            || self.ime.is_some()
            || self.dialog.is_some()
            || self.panes.is_empty()
        {
            return;
        }
        if self.panes.len() == 1 {
            let other = &split.other.path;
            if !self.tabs.contains(other) {
                return;
            }
            if !self.docs.contains_key(other) {
                self.navigation.pending = Some((id + 1, split));
                let path = self
                    .navigation
                    .pending
                    .as_ref()
                    .unwrap()
                    .1
                    .other
                    .path
                    .clone();
                self.open_resolved(path, None, true, false);
                return;
            }
            self.switch(other.clone(), None, true, false);
        }
        if self.panes.len() != 2 || self.panes[1].path != split.other.path {
            return;
        }
        let t = split.other;
        let d = &self.docs[&t.path];
        let second = &mut self.panes[1];
        if d.pages.is_none() {
            let text = d.buffer.text();
            second.sel = vec![Selection::at(boundary(text, t.cursor))];
            second.view.anchor = boundary(text, t.anchor);
            second.view.top = text.byte_to_line(second.view.anchor);
            second.view.offset = t.offset.clamp(-8192., 8192.);
            second.view.wrap = t.wrap.unwrap_or(second.view.wrap);
            if d.rich(&second.path) && !image(&second.path) {
                second.mode = match t.mode.as_str() {
                    "Reading" => Mode::Reading,
                    "Live" => Mode::Live,
                    _ => Mode::Source,
                };
            }
        }
        self.split = split.ratio.clamp(0.25, 0.75);
        if split.focus == 1 {
            self.panes.swap(0, 1)
        }
        self.active = split.focus;
        tracing::info!(active = self.active, "split restored");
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
            pinned: true,
            wrap: Some(false),
        })
        .collect();
        Session {
            roots: vec![dir.into()],
            paused: vec![],
            tabs,
            active: Some(path.clone()),
            split: None,
            recent: vec![dir.into()],
        }
        .save(dir)?;
        let saved = Session::read(dir).unwrap();
        assert_eq!(saved.tabs.len(), 1);
        assert!(saved.tabs[0].pinned);
        assert_eq!(saved.tabs[0].wrap, Some(false));
        assert_eq!(saved.tabs[0].path, path);
        fs::File::create(dir.join(NAME))?.set_len(MAX_BYTES as u64 + 1)?;
        assert!(Session::read(dir).is_none());
        Ok(())
    }
}
