//! File reads belong to the I/O queue even before a window exists. Normal
//! opens, startup and refresh share decoding and recovery policy.
use super::*;
use violet_document::data::Template;

pub(crate) struct Launch {
    pub jobs: Jobs,
    pub events: Receiver<Event>,
    pub first: Option<PathBuf>,
}

impl Launch {
    // A single explicit local document has no previous place, selection or
    // tab to evict. Reserve its ID before any other request can be queued.
    pub fn begin(config: &Config, open: &[PathBuf]) -> Self {
        let (jobs, events) = Jobs::new();
        let first = Self::candidate(open).filter(|path| {
            let request = OpenRequest::background(path.clone(), 1);
            let template = Self::template(config, path).map(|t| (t, 1));
            request.submit(&jobs, config, None, template, Cancel::default())
        });
        Self {
            jobs,
            events,
            first,
        }
    }

    fn candidate(open: &[PathBuf]) -> Option<PathBuf> {
        let [path] = open else { return None };
        if !path.is_absolute() || ws::remote(path) || line_target(path).is_some() {
            return None;
        }
        ws::canonicalize(path).ok()
    }

    fn template(config: &Config, path: &Path) -> Option<Template> {
        let Analysis::Data(template) = Analysis::for_path(path, config) else {
            return None;
        };
        let automatic = trajectory::json(template.format)
            && !config.formats.get(&extension(path)).is_some_and(|m| m.2);
        (template.open_as_data || automatic).then_some(template)
    }
}

impl OpenRequest {
    fn submit(
        mut self,
        jobs: &Jobs,
        config: &Config,
        base_generation: Option<(u64, u64)>,
        initial: Option<(Template, u64)>,
        token: Cancel,
    ) -> bool {
        let select = config.trace_selector();
        let background = self.id == 0;
        let queued = tracing::enabled!(tracing::Level::INFO).then(Instant::now);
        jobs.files(ws::remote(&self.key), true, move |fs, s| {
            let queue_us = queued.map(|t| t.elapsed().as_micros());
            let path = &self.key;
            let result = (|| -> anyhow::Result<_> {
                let f = if tex::is_pdf(path) {
                    anyhow::ensure!(path.is_absolute() && path.is_file(), "Select a local PDF");
                    ws::Loaded {
                        paged: false,
                        path: path.to_owned(),
                        rope: Rope::new(),
                        hash: [0; 32],
                        readonly: true,
                        len: 0,
                        bom: false,
                        offset: 0,
                    }
                } else if image(path) {
                    let label = "![](<violet-current-image>)";
                    let mut f = ws::Loaded {
                        paged: false,
                        path: path.to_owned(),
                        rope: Rope::from_str(label),
                        hash: [0; 32],
                        readonly: true,
                        len: 0,
                        bom: false,
                        offset: 0,
                    };
                    f.hash = fs.fingerprint(path)?;
                    f
                } else {
                    fs.load_document(path, &token, &|p, t| select(p, t).is_some())?
                };
                let draft = if background || f.readonly {
                    None
                } else {
                    ws::restore(&ws::state_dir(), &f.path)?
                };
                Ok((f, draft))
            })()
            .map_err(|e| e.to_string());
            if let (Some(start), Some(queue_us)) = (queued, queue_us) {
                tracing::info!(
                    elapsed_us = start.elapsed().as_micros(),
                    queue_us,
                    "file load finished"
                );
            }
            if let Some((generation, revision)) = base_generation
                && background
            {
                let _ = s.send_blocking(Event::Refresh(
                    self.key,
                    generation,
                    revision,
                    result.map(|pair| pair.0),
                ));
                return;
            }
            let indexing = initial.and_then(|(template, generation)| {
                let (f, draft) = result.as_ref().ok()?;
                if draft.is_some() || &f.path != path || token.stopped() {
                    return None;
                }
                initial::Index::plan(f, template, generation, &select)
            });
            self.prepared = indexing.as_ref().map(initial::Index::ticket);
            // Always send the editable buffer first. The index is optional
            // and its ticket is cancelled if the request is no longer live.
            if s.send_blocking(Event::Loaded(self, result)).is_ok()
                && let Some(index) = indexing
            {
                index.run(s);
            }
        })
    }
}

impl Violet {
    pub(crate) fn opening(&mut self, path: &Path) {
        self.message = if self.chinese() {
            format!("正在打开 {}…", filename(path))
        } else {
            format!("Opening {}…", filename(path))
        };
    }

    pub(crate) fn load_file(
        &mut self,
        path: PathBuf,
        line: Option<usize>,
        split: bool,
        preview: bool,
        id: u64,
    ) {
        if id != 0 {
            self.opening(&path);
        }
        let base_generation = self
            .docs
            .get(&path)
            .map(|d| (d.generation, d.buffer.revision()));
        let resume_view =
            (base_generation.is_none() && self.tabs.contains(&path)).then_some(self.view_serial);
        let preview = preview && resume_view.is_none();
        let token = Cancel::default();
        if preview {
            self.preview_load.stop();
            self.preview_load = token.clone();
        }
        let request = OpenRequest {
            id,
            key: path,
            line,
            split,
            preview,
            resume_view,
            prepared: None,
        };
        if !request.submit(&self.jobs, &self.config, base_generation, None, token) {
            self.message = "File queue busy".into()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_single_local_path_gets_an_early_read() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("示例.jsonl");
        fs::write(&path, "{\"role\":\"user\",\"content\":\"北京\"}\r\n").unwrap();
        let canonical = ws::canonicalize(&path).unwrap();
        assert_eq!(
            Launch::candidate(std::slice::from_ref(&path)),
            Some(canonical.clone())
        );
        assert!(Launch::candidate(&[]).is_none());
        assert!(Launch::candidate(&[path.clone(), path.clone()]).is_none());
        assert!(Launch::candidate(&[PathBuf::from(format!("{}:3", path.display()))]).is_none());
        let launch = Launch::begin(&Config::default(), &[path]);
        assert_eq!(launch.first, Some(canonical.clone()));
        assert!(launch.jobs.low.get().is_none());
        assert!(launch.jobs.remote.iter().all(|q| q.get().is_none()));
        let Event::Loaded(request, Ok((loaded, None))) = launch.events.recv_blocking().unwrap()
        else {
            panic!("the buffer must arrive before the index");
        };
        assert_eq!(loaded.path, canonical);
        let ticket = request.prepared.expect("structured index");
        let Event::Parsed {
            document,
            token,
            generation,
            ..
        } = launch.events.recv_blocking().unwrap()
        else {
            panic!("expected an index built by the original file worker");
        };
        assert_eq!(generation, ticket.generation);
        assert!(
            document
                .snapshot()
                .unwrap()
                .source
                .is_instance(&loaded.rope)
        );
        assert!(!token.stopped());
        drop(ticket);
        assert!(token.stopped());
    }

    #[test]
    fn explicit_source_mounts_override_the_auto_reader() {
        let config: Config = toml::from_str(
            r#"[formats]
                runlog={template="jsonl", schema="codex", view="source"}
                alt={template="json", view="data"}
                csv={template="csv", view="source"}"#,
        )
        .unwrap();
        for name in ["plain.rs", "log.runlog", "data.csv", "config.toml"] {
            assert!(Launch::template(&config, Path::new(name)).is_none());
        }
        for name in ["conversation.jsonl", "records.alt", "table.tsv"] {
            assert!(Launch::template(&config, Path::new(name)).is_some());
        }
    }
}
