//! All repository content is inert text in a synthetic, read-only tab.
use super::*;
use ws::GitView;
const PREFIX: &str = "\0violet-compare";
pub fn virtual_file(p: &Path) -> bool {
    p.starts_with(PREFIX)
}

pub struct Comparison {
    pub source: PathBuf,
    pub lines: Vec<ws::PatchLine>,
    pub colors: Arc<[u8]>,
}
/// Only the latest explicitly reviewed worktree snapshot is retained. A
/// staged hunk can refer to different lines and must never color the editor.
pub struct Gutter {
    pub path: PathBuf,
    pub version: ws::review::Version,
    pub colors: Arc<[u8]>,
}
fn marks_for_source(lines: &[ws::PatchLine], count: usize) -> Arc<[u8]> {
    let mut colors = vec![0; count];
    for line in lines {
        let Some(n) = line.target else { continue };
        let at = n.saturating_sub(1).min(count.saturating_sub(1));
        if let Some(color) = colors.get_mut(at) {
            match line.sign {
                b'-' => *color = b'-',
                b'+' if *color == b'-' => *color = b'@',
                b'+' => *color = b'+',
                _ => {}
            }
        }
    }
    colors.into()
}
pub struct ResultView {
    pub gutter: Option<Gutter>,
    pub id: u64,
    pub origin: u64,
    pub path: PathBuf,
    pub view: GitView,
    pub result: Result<(Rope, Vec<ws::PatchLine>), String>,
}
impl Violet {
    pub fn inspection(&mut self, path: PathBuf, view: GitView) {
        if !path.is_absolute() || tex::is_pdf(&path) || image(&path) {
            self.message = "Select a local text file".into();
            return;
        }
        self.inspection_id += 1;
        let id = self.inspection_id;
        let origin = self.view_serial;
        let source = self
            .docs
            .get(&path)
            .filter(|d| {
                view == GitView::Changes
                    && !d.unsaved()
                    && !d.conflict
                    && !d.readonly
                    && d.pages.is_none()
                    && d.lines <= 1 << 20
                    && d.len <= ANALYSIS_LIMIT as u64
            })
            .map(|d| (d.hash, d.version(), d.lines));
        if !self.jobs.submit(true, move |out| {
            let source = source.filter(|s| ws::fingerprint(&path).ok() == Some(s.0));
            let fetch = || -> anyhow::Result<_> {
                if view == GitView::Disk {
                    let f = ws::load(&path, 0)?;
                    anyhow::ensure!(!f.paged && f.path == path, "Disk file unavailable");
                    return Ok((f.rope, vec![]));
                }
                let root = ws::repo_root(&path).ok_or_else(|| anyhow::anyhow!("No repository"))?;
                let text = ws::read_view(&root, &path, &view)?;
                let marks = if matches!(view, GitView::Revision(_)) {
                    vec![]
                } else {
                    anyhow::ensure!(!text.is_empty(), "No changes in this comparison");
                    ws::patch_lines(&text)
                };
                Ok((Rope::from_str(text.trim_start_matches('\u{feff}')), marks))
            };
            let result = fetch().map_err(|e| e.to_string());
            let gutter = source.and_then(|(hash, version, count)| {
                let (_, lines) = result.as_ref().ok()?;
                (ws::fingerprint(&path).ok() == Some(hash)).then(|| Gutter {
                    path: path.clone(),
                    version,
                    colors: marks_for_source(lines, count),
                })
            });
            let _ = out.send_blocking(Event::Inspection(Box::new(ResultView {
                gutter,
                id,
                origin,
                path,
                view,
                result,
            })));
        }) {
            self.message = "File queue busy".into()
        }
    }

    pub fn inspect_file(&mut self, view: GitView) {
        if self.panes.is_empty() {
            return;
        }
        let doc = self.current();
        let file = doc
            .comparison
            .as_ref()
            .map_or_else(|| self.pane().path.clone(), |c| c.source.clone());
        self.inspection(file, view);
    }

    pub fn show_inspection(&mut self, item: ResultView) {
        if self.inspection_id != item.id
            || self.view_serial != item.origin
            || self.ime.is_some()
            || self.dialog.is_some()
            || self.palette.is_some()
        {
            return;
        }
        if item.view == GitView::Changes {
            self.navigation.gutter = item.gutter.filter(|g| {
                self.docs
                    .get(&g.path)
                    .is_some_and(|d| d.version() == g.version && !d.unsaved() && !d.conflict)
            });
            if let Some(g) = &self.navigation.gutter {
                tracing::info!(rows = g.colors.len(), "working tree gutter");
            }
        }
        let (text, lines) = match item.result {
            Ok(r) => r,
            Err(s) => {
                self.message = s;
                return;
            }
        };
        let label = match &item.view {
            GitView::Disk => self.tr("Disk copy"),
            GitView::Changes => self.tr("Working changes"),
            GitView::Staged => self.tr("Staged changes"),
            GitView::Revision(id) => &id[..8],
        };
        let tag = format!("{} · {}", filename(&item.path), label);
        let key = Path::new(PREFIX)
            .join(item.path.to_string_lossy().replace(['/', '\\'], "⁄"))
            .join(tag);
        let n = lines
            .iter()
            .position(|l| matches!(l.sign, b'-' | b'+'))
            .unwrap_or_default();
        let colors = lines.iter().map(|l| l.sign).collect();
        let split = item.view == GitView::Disk;
        let cursor = self
            .panes
            .get(self.active)
            .filter(|p| p.path == item.path)
            .map(|p| self.current().buffer.text().byte_to_line(p.cursor()));
        self.serial += 1;
        let mut f = FileDoc::new(
            ws::Loaded {
                path: key.clone(),
                len: text.len_bytes() as u64,
                rope: text,
                hash: [0; 32],
                paged: false,
                readonly: true,
                bom: false,
                offset: 0,
            },
            self.serial,
            &self.config,
        );
        f.analysis = if lines.is_empty() && violet_document::supported(&extension(&item.path)) {
            Analysis::Code(extension(&item.path))
        } else {
            Analysis::Plain
        };
        f.comparison = Some(Box::new(Comparison {
            source: item.path,
            lines,
            colors,
        }));
        self.docs.insert(key.clone(), f);
        self.switch(
            key,
            Some(1 + if split { cursor.unwrap_or_default() } else { n }),
            split,
            true,
        );
        self.message = self
            .tr(if split {
                "Disk copy · read only"
            } else {
                "Read only · Enter to go to file"
            })
            .to_owned();
    }

    pub fn comparison_jump(&mut self, split: bool) -> bool {
        if self.panes.is_empty() || self.palette.is_some() {
            return false;
        }
        let Some(view) = &self.current().comparison else {
            return false;
        };
        let n = self
            .current()
            .buffer
            .text()
            .byte_to_line(self.pane().cursor());
        let target = if view.lines.is_empty() {
            n + 1
        } else if let Some(j) = view.lines.get(n).and_then(|l| l.target) {
            j
        } else {
            self.message = "Choose a changed line".into();
            return true;
        };
        let src = view.source.clone();
        if let Some(i) = self.panes.iter().position(|p| p.path == src) {
            self.active = i;
            self.switch(src, Some(target), false, true);
        } else {
            self.open(src, Some(target), split, false);
        }
        true
    }
}

#[test]
fn working_changes_mark_original_positions_without_sizing_from_patch_headers() {
    let diff = "--- a/file\n+++ b/file\n@@ -1,3 +1,4 @@\n a\n-b\n+new b\n+second\n c\n@@ -20,1 +20,0 @@\n-end\n";
    let lines = ws::patch_lines(diff);
    assert_eq!(&*marks_for_source(&lines, 5), &[0, b'@', b'+', 0, b'-']);
    assert!(marks_for_source(&lines, 0).is_empty());
}
