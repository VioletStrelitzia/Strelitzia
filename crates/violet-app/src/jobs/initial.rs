//! The first explicitly opened data document can start indexing as soon as
//! its file worker finishes reading. Both events travel down the same queue.
use super::*;
use violet_document::data::{Template, trajectory::Schema};

pub(super) struct Index {
    path: PathBuf,
    text: Rope,
    generation: u64,
    template: Template,
    schema: Option<Arc<Schema>>,
    cancel: Cancel,
    pub stream: Option<(Instant, violet_document::data::trajectory::Progressive)>,
}

/// Held by the load event until the document takes over. Discarding a stale
/// open, changing schema or closing the tab drops Running and stops the job.
pub(super) struct Ticket {
    pub generation: u64,
    template: Template,
    schema: Option<Arc<Schema>>,
    state: ParseState,
}

impl Ticket {
    pub fn attach(self, file: &mut FileDoc) {
        if self.generation == file.generation
            && file.template() == Some(self.template)
            && match (&self.schema, &file.schema) {
                (Some(a), Some(b)) => Arc::ptr_eq(a, b),
                (None, None) => true,
                _ => false,
            }
        {
            file.parse = self.state;
        }
    }
}

impl Index {
    pub fn plan(
        file: &ws::Loaded,
        mut template: Template,
        generation: u64,
        select: &impl Fn(&Path, &Rope) -> Option<Arc<Schema>>,
    ) -> Option<Self> {
        if file.paged || file.rope.len_bytes() == 0 {
            return None;
        }
        let schema = select(&file.path, &file.rope);
        let limit = if schema.is_some() {
            template.open_as_data = true;
            ws::TRACE_LIMIT as usize
        } else {
            ANALYSIS_LIMIT
        };
        if !template.open_as_data || file.rope.len_bytes() > limit {
            return None;
        }
        Some(Self {
            path: file.path.clone(),
            text: file.rope.clone(),
            generation,
            template,
            schema,
            cancel: Cancel::default(),
            stream: None,
        })
    }

    pub fn ticket(&self) -> Ticket {
        Ticket {
            generation: self.generation,
            template: self.template,
            schema: self.schema.clone(),
            state: ParseState::Running(self.cancel.clone()),
        }
    }

    pub fn run(self, events: &Sender<Event>) {
        let cancelled = || self.cancel.stopped();
        if cancelled() {
            return;
        }
        let now = Instant::now();
        let doc = if let Some(schema) = self.schema {
            if let Some((started, stream)) = self.stream.filter(|(_, s)| s.matches(&schema)) {
                let doc = stream.finish(&self.text, cancelled);
                tracing::info!(
                    overlap_us = started.elapsed().as_micros(),
                    "streaming index complete"
                );
                doc
            } else {
                Document::for_trajectory(
                    self.template.format,
                    &self.text,
                    &schema,
                    None,
                    false,
                    cancelled,
                )
            }
        } else {
            Document::for_template(self.template, &self.text, None, true, cancelled)
        };
        if !cancelled() {
            tracing::info!(
                elapsed_us = now.elapsed().as_micros(),
                "initial data indexed"
            );
            let _ = events.send_blocking(Event::Parsed {
                path: self.path,
                token: self.cancel,
                generation: self.generation,
                revision: 0,
                document: Arc::new(doc),
                projection_unchanged: false,
                rebuild_us: now.elapsed().as_micros() as u64,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn loaded(path: &str, text: &str) -> ws::Loaded {
        ws::Loaded {
            path: path.into(),
            rope: Rope::from_str(text),
            hash: [0; 32],
            readonly: false,
            paged: false,
            offset: 0,
            len: text.len() as u64,
            bom: false,
        }
    }

    #[cfg(feature = "md-native")]
    #[test]
    fn only_editable_size_local_markdown_extends_the_analysis_limit() {
        let config = Config::default();
        let create = |path: &str| FileDoc::new(loaded(path, "note"), 1, &config);
        let local = create("sample.md");
        assert!(!local.allows_window(ANALYSIS_LIMIT));
        assert!(local.allows_window(ANALYSIS_LIMIT + 1));
        assert!(local.allows_window(ws::EDIT_LIMIT as usize));
        assert!(!local.allows_window(ws::EDIT_LIMIT as usize + 1));
        let mut remote = loaded("test.md", "note");
        remote.path = ws::remote_root("ssh://sample-server/notes/example.md").unwrap();
        assert!(!FileDoc::new(remote, 2, &config).allows_window(ANALYSIS_LIMIT + 1));
        for path in [
            "sample.csv",
            "sample.jsonl",
            "note.py",
            "test.png",
            "sample.mmd",
            "sample.txt",
        ] {
            assert!(!create(path).allows_window(ANALYSIS_LIMIT + 1));
        }
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("paged.md");
        std::fs::File::create(&path)
            .unwrap()
            .set_len(ws::EDIT_LIMIT + 1)
            .unwrap();
        let paged = FileDoc::new(ws::load(&path, 0).unwrap(), 3, &config);
        assert!(paged.pages.is_some() && paged.readonly && !paged.can_parse());
    }

    #[test]
    fn index_matches_the_received_buffer_and_cancels_with_the_tab() {
        let config = Config::default();
        let select = config.trace_selector();
        for (ext, text, trace) in [
            (
                "jsonl",
                "{\"role\":\"user\",\"content\":\"北京\"}\r\n",
                true,
            ),
            ("json", r#"[{"role":"user","content":"one"}]"#, true),
            ("csv", "station,value\r\nlake,1\r\n", false),
        ] {
            let f = loaded(&format!("sample.{ext}"), text);
            let job = Index::plan(&f, config.template(ext).unwrap(), 9, &select).unwrap();
            let ticket = job.ticket();
            let mut file = FileDoc::new(f, 9, &config);
            ticket.attach(&mut file);
            assert!(matches!(file.parse, ParseState::Running(_)));
            let (tx, rx) = bounded(2);
            job.run(&tx);
            let Event::Parsed {
                generation,
                revision,
                document,
                token,
                ..
            } = rx.try_recv().unwrap()
            else {
                panic!("expected an indexed document");
            };
            assert_eq!(generation, file.generation);
            assert_eq!(revision, file.buffer.revision());
            assert!(!token.stopped());
            let snapshot = document.snapshot().unwrap();
            assert!(snapshot.source.is_instance(file.buffer.text()));
            assert_eq!(
                matches!(snapshot.model, violet_document::data::Model::Timeline(_)),
                trace
            );
            drop(file);
            assert!(token.stopped());
        }
    }

    #[test]
    fn stale_tickets_cannot_publish_or_replace_source_only_files() {
        let config = Config::default();
        let select = config.trace_selector();
        let template = config.template("jsonl").unwrap();
        let f = loaded("test.jsonl", r#"{"role":"user","content":"one"}"#);
        let job = Index::plan(&f, template, 9, &select).unwrap();
        let mut newer = FileDoc::new(f, 10, &config);
        job.ticket().attach(&mut newer);
        assert!(job.cancel.stopped());
        let (tx, rx) = bounded(1);
        job.run(&tx);
        assert!(rx.is_empty());
        assert!(matches!(newer.parse, ParseState::Deferred));
        let mut plain = loaded("test.jsonl", r#"{"role":"manager","content":"one"}"#);
        assert!(Index::plan(&plain, template, 11, &select).is_none());
        plain.paged = true;
        assert!(Index::plan(&plain, template, 12, &|_, _| panic!()).is_none());
    }
}
