//! Quick preferences share the same file and serialized writer as manual edits.
use super::*;
use language::Language;

#[derive(Default)]
pub(super) struct Panel {
    pub row: Option<usize>,
    pub pending: usize,
    pub error: Option<&'static str>,
}

#[derive(Clone)]
pub(super) enum Change {
    Library(String, PathBuf),
    Language(Language),
    Theme(&'static str),
    Width(Width),
    Restore(bool),
    PdfContinuous(bool),
}

const INVALID: &str = "Invalid settings.toml. Fix it before saving.";
const FAILED: &str = "Could not write settings.toml. Check file permissions or external changes.";

// Use TOML's source spans so comments, CRLFs, quoted keys and unknown tables survive.
fn patch(mut text: String, change: Change) -> Result<String, &'static str> {
    let fields: HashMap<String, toml::Spanned<serde::de::IgnoredAny>> =
        toml::from_str(&text).map_err(|_| INVALID)?;
    let (key, value) = match change {
        Change::Library(key, path) => {
            // Only insert new names. A concurrent settings write must never redirect a library.
            if !violet_workbench::citation::valid_name(&key) || !path.is_absolute() {
                return Err(INVALID);
            }
            let current: Config = toml::from_str(&text).map_err(|_| INVALID)?;
            if let Some(existing) = current.libraries.get(&key) {
                return if existing == &path {
                    Ok(text)
                } else {
                    Err(INVALID)
                };
            }
            let newline = if text.contains("\r\n") { "\r\n" } else { "\n" };
            let value = toml::Value::from(path.to_str().ok_or(INVALID)?).to_string();
            let line = format!("{key} = {value}{newline}");
            if fields.contains_key("libraries") {
                let mut offset = 0;
                for row in text.split_inclusive('\n') {
                    offset += row.len();
                    if row.split('#').next().unwrap_or_default().trim() == "[libraries]" {
                        let entry = if row.ends_with('\n') {
                            line.clone()
                        } else {
                            format!("{newline}{line}")
                        };
                        text.insert_str(offset, &entry);
                        break;
                    }
                }
            } else {
                text.push_str(&format!("{newline}[libraries]{newline}{line}"));
            }
            let updated: Config = toml::from_str(&text).map_err(|_| INVALID)?;
            if updated.libraries.get(&key) != Some(&path) {
                return Err(INVALID);
            }
            return Ok(text);
        }
        Change::Language(lang) => (
            "language",
            toml::Value::from(if lang == Language::Chinese {
                "zh-CN"
            } else {
                "en"
            }),
        ),
        Change::Theme(name) => ("theme", toml::Value::from(name)),
        Change::Width(width) => (
            "width",
            toml::Value::from(match width {
                Width::Fluid => "fluid",
                Width::Focus => "focus",
                Width::Full => "full",
            }),
        ),
        Change::PdfContinuous(on) => ("pdf_continuous", toml::Value::from(on)),
        Change::Restore(on) => ("restore_session", toml::Value::from(on)),
    };
    let value = value.to_string();
    if let Some(old) = fields.get(key) {
        text.replace_range(old.span(), &value);
    } else {
        let newline = if text.contains("\r\n") { "\r\n" } else { "\n" };
        text.insert_str(0, &format!("{key} = {value}{newline}"));
    }
    toml::from_str::<Config>(&text).map_err(|_| INVALID)?;
    Ok(text)
}

pub(super) fn write(path: &Path, change: Option<Change>) -> Result<(), &'static str> {
    let (mut text, bom, expected) = match path.symlink_metadata() {
        Ok(_) if change.is_none() => return Ok(()),
        Ok(meta) if meta.is_file() && meta.len() <= 1 << 20 => {
            let file = ws::load(path, 0).map_err(|_| FAILED)?;
            if file.readonly {
                return Err(FAILED);
            }
            let text = file.rope.to_string();
            toml::from_str::<Config>(&text).map_err(|_| INVALID)?;
            (text, file.bom, Some(file.hash))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            fs::create_dir_all(path.parent().ok_or(FAILED)?).map_err(|_| FAILED)?;
            (String::new(), false, None)
        }
        _ => return Err(FAILED),
    };
    if let Some(change) = change {
        text = patch(text, change)?;
    } else {
        text.push_str("# Violet\n# language = \"zh-CN\"\n# theme = \"system\"\n# width = \"fluid\"\n# restore_session = false\n");
    }
    ws::save(path, &Rope::from_str(&text), bom, expected).map_err(|_| FAILED)?;
    Ok(())
}

pub(super) const OPTIONS: &[(&str, &[&str])] = &[
    ("Language", &["中文", "English"]),
    ("Theme", &["System", "Light", "Dark"]),
    ("Reading width", &["Fluid", "Focused", "Full"]),
    ("Restore session on startup", &[]),
];

impl Violet {
    pub(super) fn setting_value(&self, row: usize) -> usize {
        match row {
            0 => usize::from(!self.chinese()),
            1 => match self.config.theme.as_deref() {
                Some("light") => 1,
                Some("dark") => 2,
                _ => 0,
            },
            2 => match self.width {
                Width::Fluid => 0,
                Width::Focus => 1,
                Width::Full => 2,
            },
            _ => usize::from(self.config.restore_session),
        }
    }

    pub(super) fn set_theme(&mut self, theme: &'static str, w: &Window) {
        self.config.theme = Some(theme.into());
        self.theme = self.config.theme(w.appearance());
        self.persist_setting(Some(Change::Theme(theme)));
    }

    pub(super) fn set_reading_width(&mut self, width: Width) {
        self.width = width;
        for pane in &mut self.panes {
            pane.view.width = width;
            for place in pane.back.iter_mut().chain(&mut pane.forward) {
                place.width = width;
            }
        }
        for place in self.places.values_mut() {
            place.width = width;
        }
        self.persist_setting(Some(Change::Width(width)));
    }

    pub(super) fn choose_setting(&mut self, row: usize, index: usize, w: &Window) {
        self.settings.row = Some(row);
        match row {
            0 => {
                self.config.language = [Language::Chinese, Language::English][index];
                self.persist_setting(Some(Change::Language(self.config.language)));
            }
            1 => self.set_theme(["system", "light", "dark"][index], w),
            2 => self.set_reading_width([Width::Fluid, Width::Focus, Width::Full][index]),
            3 => {
                self.config.restore_session = index != 0;
                self.persist_setting(Some(Change::Restore(self.config.restore_session)));
            }
            _ => self.persist_setting(None),
        }
    }

    pub(super) fn persist_setting(&mut self, change: Option<Change>) {
        self.settings.error = None;
        if change.is_some()
            && self
                .docs
                .get(&config_path())
                .is_some_and(|d| d.unsaved() || d.save.is_some() || d.conflict)
        {
            self.settings_error("Save or close the edited settings.toml first.");
        } else if self.jobs.write(jobs::Write::Settings(change)) {
            self.settings.pending += 1;
        } else {
            self.settings_error("Save queue full; retry");
        }
    }

    fn settings_error(&mut self, error: &'static str) {
        self.settings.error = Some(error);
        self.message = format!(
            "{} · {}",
            self.tr("Only applied to this window"),
            self.tr(error)
        );
    }

    pub(super) fn settings_written(
        &mut self,
        open: bool,
        result: Result<(), &'static str>,
        w: &mut Window,
    ) {
        self.settings.pending -= 1;
        if let Err(error) = result {
            self.settings_error(error);
        } else if open && self.settings.row == Some(OPTIONS.len()) {
            self.dismiss();
            w.notify_text_input_changed(&self.focus);
            self.open(config_path(), None, false, false);
        }
    }

    pub(super) fn settings_key(&mut self, key: &str, shift: bool, chord: &str, w: &mut Window) {
        let Some(row) = self.settings.row else { return };
        let count = OPTIONS.len() + 1;
        if key == "escape" || chord == self.shortcut("settings") {
            self.dismiss();
        } else if matches!(key, "tab" | "up" | "down") {
            let back = key == "up" || (key == "tab" && shift);
            self.settings.row = Some((row + if back { count - 1 } else { 1 }) % count);
        } else if let Some((_, choices)) = OPTIONS.get(row) {
            let n = choices.len().max(2);
            let old = self.setting_value(row);
            let next = match key {
                "left" => (old + n - 1) % n,
                "right" | "space" => (old + 1) % n,
                "enter" if choices.is_empty() => 1 - old,
                "enter" => old,
                _ => return,
            };
            self.choose_setting(row, next, w);
        } else if matches!(key, "enter" | "space") {
            self.choose_setting(row, 0, w);
        }
    }
}

#[test]
fn edit_only_top_level_preferences() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.toml");
    let change = Some(Change::Language(Language::English));
    write(&path, change.clone()).unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), "language = \"en\"\n");
    let text = "# custom\r\n'language'  = 'zh'  # UI\r\n[fonts]\r\nmono='My Mono'\r\n[keys]\r\nlanguage='ctrl-l'\r\n";
    fs::write(&path, text).unwrap();
    write(&path, change.clone()).unwrap();
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        text.replace("'zh'", "\"en\"")
    );
    for (change, expected) in [
        (Change::Theme("dark"), "theme = \"dark\"\r\n"),
        (Change::Width(Width::Focus), "width = \"focus\"\r\n"),
        (Change::PdfContinuous(false), "pdf_continuous = false\r\n"),
        (Change::Restore(true), "restore_session = true\r\n"),
    ] {
        fs::write(&path, text).unwrap();
        write(&path, Some(change)).unwrap();
        let saved = fs::read_to_string(&path).unwrap();
        assert!(
            saved.starts_with(expected),
            "unexpected preference result: {saved:?}"
        );
        assert!(saved.contains("# custom\r\n'language'  = 'zh'  # UI\r\n"));
        assert!(saved.contains("[fonts]\r\nmono='My Mono'\r\n[keys]\r\nlanguage='ctrl-l'\r\n"));
    }
    for invalid in ["[bad", "language = 100"] {
        fs::write(&path, invalid).unwrap();
        assert_eq!(write(&path, change.clone()), Err(INVALID));
        assert_eq!(fs::read_to_string(&path).unwrap(), invalid);
    }
    fs::remove_file(&path).unwrap();
    write(&path, None).unwrap();
    let created = fs::read_to_string(&path).unwrap();
    assert!(created.contains("# language = \"zh-CN\""));
    toml::from_str::<Config>(&created).unwrap();
}

#[test]
fn local_bindings_keep_earlier_aliases_and_comments() {
    let base = std::env::current_dir().unwrap();
    let s = patch(
        "language='en'\r\n# note\r\n".into(),
        Change::Library("books".into(), base.join("library")),
    )
    .unwrap();
    let s = patch(s, Change::Library("books2".into(), base.join("中文 书库"))).unwrap();
    let t: Config = toml::from_str(&s).unwrap();
    assert!(s.contains("# note\r\n"));
    assert_eq!(t.libraries["books2"], base.join("中文 书库"));
    assert!(patch(s, Change::Library("books".into(), base.join("other"))).is_err());
}
