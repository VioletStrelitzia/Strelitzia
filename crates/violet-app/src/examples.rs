//! Built-in samples are ordinary editable buffers with an explicit Save As.
//! Never open a file under the installation directory for writing.
use super::*;

pub(crate) struct Example {
    pub title: &'static str,
    pub name: &'static str,
    body: &'static str,
}

pub(crate) const EXAMPLES: &[Example] = &[
    Example {
        title: "Markdown · formulas and tasks",
        name: "Welcome.md",
        body: include_str!("../../../docs/example/Welcome.md"),
    },
    Example {
        title: "CSV · edit a spreadsheet",
        name: "observations.csv",
        body: include_str!("../../../docs/data/observations.csv"),
    },
    Example {
        title: "Python · run and navigate code",
        name: "train.py",
        body: include_str!("../../../docs/example/train.py"),
    },
    Example {
        title: "JSON · explore a tree",
        name: "stations.json",
        body: include_str!("../../../docs/data/stations.json"),
    },
    Example {
        title: "Mermaid · edit a diagram",
        name: "Workspace.mmd",
        body: include_str!("../../../docs/example/Workspace.mmd"),
    },
    Example {
        title: "JSONL · follow a conversation",
        name: "rollout.jsonl",
        body: include_str!("../../../docs/traces/rollout.jsonl"),
    },
];

impl Violet {
    pub(crate) fn open_example(&mut self, i: usize) {
        let Some(ex) = EXAMPLES.get(i) else { return };
        self.dismiss();
        let content = if i == 0 && !self.chinese() {
            include_str!("../../../docs/example/Welcome.en.md")
        } else {
            ex.body
        };
        self.new_document(Some(ex.name), content);
        if ex.name.ends_with(".json") && self.current().template().is_some() {
            self.set_data_mode("data")
        }
        self.message = if ex.name.ends_with(".jsonl")
            && !modules::available(violet_modules::Kind::Trajectory)
        {
            "Install the trajectory module to read this as a conversation"
        } else {
            "Choose a location on save"
        }
        .into();
    }
}
