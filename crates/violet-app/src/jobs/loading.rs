//! File reads belong to the I/O queue even before a window exists. Normal
//! opens, startup and refresh share decoding and recovery policy.
use super::*;
use violet_document::data::Template;

pub(crate) struct Launch {
    pub jobs: Jobs,
    pub events: Receiver<Event>,
    pub first: Option<PathBuf>,
}

#[derive(Clone, Copy)]
enum Startup {
    Normal,
    Data(Template),
    Pdf,
}

impl Launch {
    // A single explicit local document has no previous place, selection or
    // tab to evict. Reserve its ID before any other request can be queued.
    pub fn begin(config: &Config, open: &[PathBuf]) -> Self {
        let (jobs, events) = Jobs::new();
        let first = Self::candidate(open).filter(|path| {
            let request = OpenRequest::background(path.clone(), 1);
            let startup = if tex::is_pdf(path) {
                Startup::Pdf
            } else {
                Self::template(config, path).map_or(Startup::Normal, Startup::Data)
            };
            request.submit(&jobs, config, None, startup, Cancel::default())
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
        startup: Startup,
        token: Cancel,
    ) -> bool {
        let initial = match startup {
            Startup::Data(template) => Some((template, 1)),
            _ => None,
        };
        let select = config.trace_selector();
        let background = self.id == 0;
        let queued = tracing::enabled!(tracing::Level::INFO).then(Instant::now);
        jobs.files(ws::remote(&self.key), true, move |fs, s| {
            let queue_us = queued.map(|t| t.elapsed().as_micros());
            let path = &self.key;
            if !background && modules::package_path(path) {
                let result = modules::inspect(self.key).map_err(|e| e.to_string());
                let _ = s.send_blocking(Event::Package(self.id, result));
                return;
            }
            let mut stream = None;
            let mut probed = false;
            let result = (|| -> anyhow::Result<_> {
                let f = if violet_document::sheets::supported(path) {
                    let (file, workbook) = sheets::Mount::open(path, self.sheet, &token)?;
                    self.workbook = Some(workbook);
                    file
                } else if tex::is_pdf(path)
                    || violet_document::book::supported(path)
                    || (!ws::remote(path) && violet_document::book::is_palm_text(path))
                {
                    let (file, reading) = reading::Reading::open(path)?;
                    self.reading = Some(reading);
                    file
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
                } else if initial
                    .is_some_and(|(t, _)| t.format == violet_document::data::Format::JsonLines)
                    && !ws::remote(path)
                    && std::env::var_os("VIOLET_SERIAL_TRACE").is_none()
                    && !ws::journal_path(&ws::state_dir(), path)
                        .try_exists()
                        .unwrap_or(true)
                {
                    ws::load_progress(path, &|p, t| select(p, t).is_some(), |len, t| {
                        if len < 8 << 20 {
                            return;
                        }
                        if !probed {
                            probed = true;
                            if let Some(schema) = select(path, t) {
                                let id = self.id;
                                let key = path.clone();
                                let events = s.clone();
                                let start = Instant::now();
                                stream = violet_document::data::trajectory::Progressive::start(
                                    schema,
                                    move |items| {
                                        let _ = events.try_send(Event::FirstTrace(
                                            id,
                                            key.clone(),
                                            items,
                                        ));
                                    },
                                )
                                .map(|v| (start, v));
                            }
                        }
                        if let Some((_, state)) = &mut stream {
                            state.feed(t)
                        }
                    })?
                } else {
                    fs.load_document(path, &token, &|p, t| select(p, t).is_some())?
                };
                let draft = if background || f.readonly {
                    None
                } else {
                    ws::restore_exact(&ws::state_dir(), &f.path)?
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
                if draft.is_some()
                    || self.workbook.is_some()
                    || self.reading.is_some()
                    || &f.path != path
                    || token.stopped()
                {
                    return None;
                }
                let mut job = initial::Index::plan(f, template, generation, &select)?;
                job.stream = stream.take();
                Some(job)
            });
            self.prepared = indexing.as_ref().map(initial::Index::ticket);
            // Start the PDF on this worker while the desktop initializes.
            // Publish the tab first so even a slow page never shows Home.
            #[cfg(not(windows))]
            let first = self
                .reading
                .as_mut()
                .filter(|_| matches!(startup, Startup::Pdf))
                .map(|r| {
                    let stop = Cancel::default();
                    r.waiting_for_pdf = Some(stop.clone());
                    (self.key.clone(), r.unit + 1, stop)
                });
            if s.send_blocking(Event::Loaded(self, result)).is_err() {
                return;
            }
            #[cfg(not(windows))]
            if let Some((path, page, stop)) = first {
                let image = tex::first_page(&path, page, &stop);
                if !stop.stopped() {
                    let _ = s.send_blocking(Event::Typeset(tex::Update::First(path, stop, image)));
                }
            }
            if let Some(index) = indexing {
                index.run(s);
            }
        })
    }
}

impl Violet {
    pub fn submit_media(&mut self) {
        if self.cache.pending.is_empty() {
            return;
        }
        let mut diagrams = self
            .assets
            .iter()
            .filter(|a| matches!(a.media, violet_document::Media::Diagram(_)))
            .count();
        for asset in &self.cache.pending {
            let diagram = matches!(asset.media, violet_document::Media::Diagram(_));
            if self.assets.len() >= 8
                || (diagram && diagrams >= 2)
                || !self.assets.insert(asset.clone())
            {
                continue;
            }
            let key = asset.clone();
            let layouts = matches!(key.media, violet_document::Media::Formula(..))
                .then(|| self.cache.formula_layouts());
            let remote = ws::remote(&key.path);
            let book = if let violet_document::Media::BookImage { key: id, index } = key.media {
                self.docs
                    .get(&key.path)
                    .and_then(|d| d.reading.as_ref())
                    .and_then(|r| r.book.as_ref())
                    .filter(|b| b.key() == id)
                    .map(|b| (b.clone(), index))
            } else {
                None
            };
            if !self.jobs.files(remote, !diagram, move |fs, s| {
                let start = Instant::now();
                let b = if let Some(layouts) = layouts {
                    key.decode_with_layouts(&layouts)
                } else if let Some((book, index)) = book {
                    book.image(index as usize)
                        .and_then(|data| key.decode_bytes(&data))
                } else if remote {
                    fs.bytes(&key.path, &mut (32 << 20), &Cancel::default())
                        .and_then(|data| key.decode_bytes(&data))
                } else {
                    key.decode()
                }
                .map_err(|e| e.to_string());
                if diagram {
                    tracing::info!(
                        elapsed_us = start.elapsed().as_micros(),
                        ok = b.is_ok(),
                        "diagram rendered"
                    );
                }
                let _ = s.send_blocking(Event::Media(key, b));
            }) {
                self.assets.remove(asset);
            } else if diagram {
                diagrams += 1;
            }
        }
    }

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
        at: OpenAt,
        split: bool,
        preview: bool,
        id: u64,
    ) {
        if id != 0 {
            if self.prompt_resume(&path) {
                return;
            }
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
            sheet: self
                .places
                .get(&path)
                .and_then(|p| p.chapter)
                .unwrap_or_default(),
            workbook: None,
            key: path,
            at,
            split,
            preview,
            resume_view,
            prepared: None,
            reading: None,
        };
        if !request.submit(
            &self.jobs,
            &self.config,
            base_generation,
            Startup::Normal,
            token,
        ) {
            self.message = "File queue busy".into()
        }
    }
}

impl Violet {
    pub(super) fn receive_document(&mut self, request: OpenRequest, result: LoadResult) {
        if request.prepared.is_none() || result.is_err() {
            self.first_trace = None
        }
        if let Some(next) = self.bulk.pop_front() {
            self.open(next, None, false, false);
        }
        let OpenRequest {
            id,
            key,
            at,
            split,
            preview,
            resume_view,
            prepared,
            reading,
            workbook,
            sheet: _,
        } = request;
        if let OpenAt::Search { query, view, .. } = &at
            && (self.open_id != id
                || self.review.id != *query
                || *view != self.view_serial
                || self.dialog.is_some()
                || self.ime.is_some())
        {
            return;
        }
        if let OpenAt::Reading { origin, .. } = &at
            && (!self.origin_current(*origin) || id != self.open_id)
        {
            self.message = "Citation cancelled · note changed".into();
            return;
        }
        let record = !matches!(at, OpenAt::Restore(..));
        if let Some(view) = resume_view
            && (view != self.view_serial
                || id != self.open_id
                || !self.tabs.contains(&key)
                || self.ime.is_some()
                || self.dialog.is_some())
        {
            return;
        }
        if preview && id != self.open_id {
            return;
        }
        if id == 0
            && !self
                .docs
                .get(&key)
                .is_some_and(|d| !d.unsaved() && d.save.is_none())
        {
            return;
        }
        let (f, draft) = match result {
            Ok(pair) => pair,
            Err(e) => {
                self.message = format!("{}: {}", filename(&key), self.tr(&e));
                return;
            }
        };
        let p = f.path.clone();
        if id != 0 && !self.docs.contains_key(&p) && self.navigation.paused.blocks(&p) {
            return;
        }
        if resume_view.is_some() && p != key {
            self.message = "File location changed · reopen it from the file tree".into();
            return;
        }
        if id != 0 && self.docs.contains_key(&p) {
            self.show_loaded(p, at, split, record);
            return;
        }
        let generation = prepared.as_ref().map_or_else(
            || {
                self.serial += 1;
                self.serial
            },
            |ticket| ticket.generation,
        );
        let mut d = FileDoc::new(f, generation, &self.config);
        if let Some(workbook) = workbook {
            workbook.attach(&mut d);
        }
        if let Some(reading) = reading {
            if reading.book.is_some() && !self.places.contains_key(&p) {
                let mut start = initial_place(p.clone(), false, self.width, &self.config);
                start.anchor = boundary(d.buffer.text(), reading.progress.byte);
                start.offset = reading.progress.offset;
                start.sel[0] = Selection::at(start.anchor);
                start.mode = Mode::Reading;
                self.places.insert(p.clone(), start);
            }
            reading.attach(&mut d);
        }
        if let Some(ticket) = prepared {
            ticket.attach(&mut d);
        }
        let mut recovered = false;
        if let Some((text, hash)) = draft
            && text != *d.buffer.text()
        {
            recovered = true;
            d.drafted = true;
            d.conflict = hash != d.hash;
            d.hash = hash;
            d.lines = text.len_lines();
            d.buffer = Buffer::new(text);
            d.buffer.recovered();
            // Detect the format from the restored content. It may
            // be a complete conversation over a previously empty file.
            d.analysis = Analysis::for_path(&p, &self.config);
            d.schema = self
                .config
                .detect_trajectory(&mut d.analysis, &p, d.buffer.text());
        }
        if id == 0 {
            for pane in &mut self.panes {
                if pane.path == p {
                    for sel in &mut pane.sel {
                        sel.head = boundary(d.buffer.text(), sel.head);
                        sel.anchor = boundary(d.buffer.text(), sel.anchor);
                    }
                    pane.view.invalidate();
                    pane.highlight = None;
                }
            }
        }
        self.docs.insert(p.clone(), d);
        if id != 0 {
            let old = self.preview.clone();
            self.show_loaded(p.clone(), at, split, record);
            self.restore_split(id);
            if preview && !recovered {
                self.preview = Some(p.clone());
                if let Some(old) = old
                    && old != p
                    && !self.panes.iter().any(|v| v.path == old)
                {
                    self.close(&old, false)
                }
            }
            if image(&p) {
                self.pane_mut().mode = Mode::Reading;
            }
            if recovered {
                self.message = "Recovered draft · original unchanged".into();
            }
            if let Some(parent) = p.parent().filter(|p| p.is_absolute()) {
                self.discover_git(parent.into(), false);
            }
            tracing::info!(
                elapsed_ms = self.start.elapsed().as_millis(),
                "buffer ready"
            );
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
