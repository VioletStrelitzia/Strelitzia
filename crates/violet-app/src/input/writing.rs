use super::*;
use violet_document::writing::Action;

impl Violet {
    pub(crate) fn writing_command(&mut self, id: &str, cx: &mut Context<Self>) -> bool {
        if self.palette.is_some()
            || self.ime.is_some()
            || !self.writable()
            || !markdown(&self.pane().path)
        {
            return false;
        }
        let action = match id {
            "enter" => Action::Continue,
            "tab" => Action::Indent,
            "outdent" => Action::Outdent,
            "task" => Action::Task,
            "table-insert-row" => Action::InsertRow,
            "table-delete-row" => Action::DeleteRow,
            "table-insert-column" => Action::InsertColumn,
            "table-delete-column" => Action::DeleteColumn,
            _ => return false,
        };
        let p = &mut self.panes[self.active];
        let doc = self.docs.get_mut(&p.path).unwrap();
        if !doc.can_parse() || doc.parsed == 0 {
            return false;
        }
        if !matches!(
            action,
            Action::Continue | Action::Indent | Action::Outdent | Action::Task
        ) && !matches!(doc.parse, ParseState::Ready)
        {
            self.message = "Wait for the document to finish parsing".into();
            return true;
        }
        match doc.doc.write_markdown(&mut doc.buffer, &mut p.sel, action) {
            Ok(Some(changes)) => {
                p.view.follow = true;
                self.after_edit(changes, cx);
            }
            Ok(None) => return false,
            Err(e) => self.message = e.into(),
        }
        true
    }
}
