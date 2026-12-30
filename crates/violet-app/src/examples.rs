//! Text samples use editable buffers with Save As. Read-only workbooks and
//! books use the same on-demand readers as user files, including annotations.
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
        title: "EPUB · highlight a passage",
        name: "Golden-angle.epub",
        body: "",
    },
    Example {
        title: "PDF · comment on a figure",
        name: "Spiral-study.pdf",
        body: "",
    },
    Example {
        title: "Excel · compare two sheets",
        name: "Angles.xlsx",
        body: "",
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

pub(crate) fn choices(query: &str) -> Vec<commands::Choice> {
    let term = query.trim().to_lowercase();
    EXAMPLES
        .iter()
        .enumerate()
        .filter(|(_, item)| {
            item.title.to_lowercase().contains(&term)
                || item.name.to_lowercase().contains(&term)
                || language::chinese(item.title).to_lowercase().contains(&term)
        })
        .map(|(i, _)| commands::Choice::Example(i))
        .collect()
}

impl Violet {
    pub(crate) fn open_example(&mut self, i: usize) {
        let Some(ex) = EXAMPLES.get(i) else { return };
        self.dismiss();
        if ex.body.is_empty() {
            let name = if ex.name.ends_with(".epub") && !self.chinese() {
                "Golden-angle-en.epub"
            } else {
                ex.name
            };
            let serial = self.open_id;
            if !self.jobs.submit(true, move |out| {
                let result = sample_file(name).map_err(|e| e.to_string());
                let _ = out.send_blocking(Event::Example(serial, result));
            }) {
                self.message = "File queue busy".into();
            }
            return;
        }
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

/// Portable binaries may have no adjacent Examples directory. Materialize
/// only the selected sample and never replace a user's existing copy.
fn sample_file(name: &str) -> anyhow::Result<PathBuf> {
    use std::io::{Read, Write};
    let bytes: &[u8] = match name {
        "Golden-angle.epub" => include_bytes!("../../../docs/example/Spiral/Golden-angle.epub"),
        "Golden-angle-en.epub" => {
            include_bytes!("../../../docs/example/Spiral/Golden-angle-en.epub")
        }
        "Spiral-study.pdf" => include_bytes!("../../../docs/example/Spiral/Spiral-study.pdf"),
        "Angles.xlsx" => include_bytes!("../../../docs/example/Spiral/Angles.xlsx"),
        _ => anyhow::bail!("Unknown sample"),
    };
    let matches = |p: &Path| -> bool {
        if !p
            .symlink_metadata()
            .is_ok_and(|m| m.is_file() && m.len() == bytes.len() as u64)
        {
            return false;
        }
        let mut actual = Vec::with_capacity(bytes.len());
        fs::File::open(p)
            .and_then(|f| f.take(bytes.len() as u64 + 1).read_to_end(&mut actual))
            .is_ok()
            && actual == bytes
    };
    if let Ok(p) = std::env::current_exe()
        && let Some(parent) = p.parent()
    {
        let local = parent.join("Examples").join(name);
        if matches(&local) {
            return Ok(local);
        }
    }
    let root = ws::state_dir()
        .join("examples")
        .join(&blake3::hash(bytes).to_hex()[..16]);
    anyhow::ensure!(root.is_absolute(), "Absolute state directory required");
    ws::private_dir(&root)?;
    let dest = root.join(name);
    if !matches(&dest) {
        let mut tmp = tempfile::NamedTempFile::new_in(root)?;
        tmp.write_all(bytes)?;
        if tmp.persist_noclobber(&dest).is_err() {
            anyhow::ensure!(
                matches(&dest),
                "Sample file differs from the packaged example"
            );
        }
    }
    Ok(dest)
}

#[test]
fn samples_can_be_found_by_task_or_filename() {
    for (keyword, name) in [
        ("框选", "Spiral-study.pdf"),
        ("xlsx", "Angles.xlsx"),
        ("EPUB", "Golden-angle.epub"),
        ("Python", "train.py"),
    ] {
        let items = choices(keyword);
        assert!(
            items
                .iter()
                .any(|c| matches!(c,commands::Choice::Example(i) if EXAMPLES[*i].name==name)),
            "{keyword}"
        );
    }
}
