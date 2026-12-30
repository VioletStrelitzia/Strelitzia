//! Prepare only the snapshots this query needs. In particular, searching for
//! filenames does not copy a Rope or open even a large or remote document.
use super::*;
use ws::review::SearchFile;

pub(super) struct Input {
    path: PathBuf,
    title: Option<String>,
    buffer: Option<OpenText>,
}
impl Input {
    pub(super) fn borrow(&self) -> SearchFile<'_> {
        SearchFile {
            path: &self.path,
            title: self.title.as_deref(),
            buffer: self.buffer.as_ref(),
        }
    }
}

impl Violet {
    pub(super) fn search_inputs(&self, tabs: bool, target: SearchTarget) -> Vec<Input> {
        if !tabs && target == SearchTarget::Names {
            return vec![];
        }
        self.tabs
            .iter()
            .filter_map(|path| {
                let buffer = if target == SearchTarget::Names || tex::is_pdf(path) || image(path) {
                    None
                } else {
                    self.docs.get(path).map(|doc| doc.snapshot_for_search(path))
                };
                if buffer.is_none() && (!tabs || target == SearchTarget::Contents) {
                    return None;
                }
                let title = (tabs
                    && (untitled(path) || compare::virtual_file(path) || log_view::is_log(path)))
                .then(|| self.tab_title(path));
                Some(Input {
                    path: path.clone(),
                    title,
                    buffer,
                })
            })
            .collect()
    }
    pub(crate) fn choose_target(&mut self, target: SearchTarget, cx: &mut Context<Self>) {
        if self.review.applying
            || self.review.navigation.is_some()
            || self.review.query.replacement.is_some()
        {
            return;
        }
        self.focus_review(0, cx);
        self.review.preferred_target = target;
        if self.review_mode() && self.review.target != target {
            self.review.target = target;
            self.update_query(cx);
        }
    }

    /// A filename is not a match at line one. Keep the cursor and mode of an
    /// existing pane; a new file should follow its normal template settings.
    pub(crate) fn jump_name(&mut self, index: usize, split: bool) {
        let Some(hit) = self.review.names.get(index) else {
            return;
        };
        let path = hit.path.clone();
        if (self.review.query.only_open || (self.roots.is_empty() && self.review.folder.is_none()))
            && !self.tabs.contains(&path)
        {
            self.message = "Document closed · search again".into();
            return;
        }
        self.review.select(Selected::Name(index));
        self.review.followed = None;
        self.dismiss();
        self.docks.close_drawers();
        self.message.clear();
        if !split && let Some(i) = self.panes.iter().position(|p| p.path == path) {
            self.active = i;
            if self.preview.as_ref() == Some(&path) {
                self.preview = None
            }
            self.view_serial += 1;
            return;
        }
        self.open_resolved(path, None, split, false);
    }
}
