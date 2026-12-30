//! Explicit login state belongs to this window. Neither a restored document
//! nor an idle Git query can create a prompt or initiate trust.
use super::*;
use commands::Kind;
use serde::Serialize;
use ws::{Auth, Endpoint};
use zeroize::Zeroizing;
pub(super) mod askpass;

const HISTORY: &str = "remote-recent-v1.toml";
const MAX_RECENT: usize = 10;

#[derive(Deserialize, Serialize, Clone)]
pub(super) struct Recent {
    pub uri: String,
    method: String,
}
impl Recent {
    pub fn auth(&self) -> Auth {
        match self.method.as_str() {
            "key" => Auth::Key,
            "password" => Auth::Password,
            _ => Auth::Auto,
        }
    }
}
#[derive(Default, Deserialize, Serialize)]
struct History {
    recent: Vec<Recent>,
}
impl History {
    fn read() -> Self {
        use std::io::Read;
        let mut buf = String::new();
        if let Ok(file) = fs::File::open(ws::state_dir().join(HISTORY))
            && file.take(128 * 1024).read_to_string(&mut buf).is_ok()
            && let Ok(mut h) = toml::from_str::<Self>(&buf)
        {
            h.recent
                .retain(|r| r.uri.starts_with("ssh://") && Endpoint::parse(&r.uri).is_ok());
            h.recent.truncate(MAX_RECENT);
            h
        } else {
            Self::default()
        }
    }
    fn remember(&mut self, entry: &Endpoint, auth: Auth) {
        let uri = entry.uri();
        self.recent.retain(|r| r.uri != uri);
        self.recent.insert(
            0,
            Recent {
                uri,
                method: match auth {
                    Auth::Auto => "auto",
                    Auth::Key => "key",
                    Auth::Password => "password",
                }
                .into(),
            },
        );
        self.recent.truncate(MAX_RECENT)
    }
    fn persist(&self) -> anyhow::Result<()> {
        session::save_state(&ws::state_dir(), HISTORY, &toml::to_string(self)?)
    }
}
pub(super) struct Attempt {
    pub id: u64,
    pub endpoint: Endpoint,
    pub cancel: Cancel,
    pub git: bool,
}
impl Drop for Attempt {
    fn drop(&mut self) {
        self.cancel.stop()
    }
}

#[derive(Default)]
pub(super) struct Remote {
    history: Option<History>,
    pub method: Auth,
    prior_password: bool,
    pub lost: HashSet<String>,
    // An open tab can outlive its last workspace root. Keep its connection
    // controls visible without putting the removed folder back in the tree.
    pub detached: BTreeMap<String, PathBuf>,
    pub attempt: Option<Attempt>,
    pub prompt: Option<askpass::Prompt>,
    secret: Zeroizing<String>,
    pub note: String,
    pub resume_install: bool,
}
pub(super) enum ResultItem {
    Directory((PathBuf, Vec<Entry>)),
    Git(Repo),
}
impl Remote {
    pub fn recents(&self) -> &[Recent] {
        self.history.as_ref().map_or(&[], |h| h.recent.as_slice())
    }
    pub fn ready(&mut self) {
        self.history.get_or_insert_with(History::read);
    }
    pub fn forget(&mut self, index: Option<usize>) {
        if let Some(h) = self.history.as_mut() {
            if let Some(i) = index {
                if i >= h.recent.len() {
                    return;
                }
                h.recent.remove(i);
            } else {
                h.recent.clear()
            }
            self.note = if h.persist().is_err() {
                "Could not write connection history".into()
            } else {
                String::new()
            };
        }
    }
    pub fn needs_secret(&self) -> bool {
        self.prompt.as_ref().is_some_and(|p| {
            !matches!(
                p.kind,
                askpass::Question::Trust | askpass::Question::Permission
            )
        })
    }
    pub fn typed(&self) -> usize {
        self.secret.chars().count()
    }
    pub fn secret_input(&mut self, text: &str) {
        if !self.needs_secret() {
            return;
        }
        if text.contains(['\0', '\r', '\n']) || self.secret.len() + text.len() > askpass::LIMIT {
            self.note = "Password must be one line, at most 1023 bytes".into();
            return;
        }
        self.note.clear();
        self.secret.push_str(text)
    }
    fn clear_prompt(&mut self) {
        self.prompt = None;
        self.secret = Zeroizing::new(String::new());
    }
    pub fn cancel(&mut self) {
        self.attempt = None;
        self.clear_prompt();
        self.note = "Connection cancelled".into();
    }
    pub fn respond(&mut self, trust: bool) {
        if self.needs_secret() && self.secret.is_empty() {
            return;
        }
        if self.needs_secret() == trust {
            return;
        }
        let Some(prompt) = self.prompt.take() else {
            return;
        };
        let answer = if trust {
            Zeroizing::new("yes".to_string())
        } else {
            std::mem::take(&mut self.secret)
        };
        let _ = prompt.reply.try_send(answer);
        self.note.clear();
    }
    pub fn question(&mut self, p: askpass::Prompt) {
        if self
            .attempt
            .as_ref()
            .is_some_and(|a| a.id == p.id && !a.cancel.stopped())
        {
            if p.kind == askpass::Question::Password {
                if self.prior_password {
                    self.note = "Check your password and try again".into()
                }
                self.prior_password = true;
            }
            self.prompt = Some(p);
            self.secret = Zeroizing::new(String::with_capacity(askpass::LIMIT));
        }
    }
    pub fn lost(&mut self, host: String) {
        self.lost.insert(host);
        self.note = "SSH disconnected".into();
    }
    pub fn method_name(method: Auth) -> &'static str {
        match method {
            Auth::Auto => "Automatic · keys then password",
            Auth::Key => "Key / SSH Agent",
            Auth::Password => "Password",
        }
    }
    pub fn cycle_method(&mut self) {
        self.method = match self.method {
            Auth::Auto => Auth::Key,
            Auth::Key => Auth::Password,
            Auth::Password => Auth::Auto,
        }
    }
}

pub(super) fn fields(p: &mut Palette, spec: &Endpoint) {
    let port = spec.port.map(|n| n.to_string()).unwrap_or_default();
    for (i, s) in [
        &spec.name,
        &spec.user,
        &port,
        spec.directory.as_deref().unwrap_or_default(),
    ]
    .into_iter()
    .enumerate()
    {
        p.fields[i] = Buffer::new(Rope::from_str(s));
        p.sel[i] = Selection::at(s.len())
    }
    p.field = 0;
    p.note.clear();
}
pub(super) fn address_edit(p: &mut Palette, s: &str) -> bool {
    if p.kind != Kind::Connect {
        return false;
    }
    if s.len() > 1
        && (s.starts_with("ssh://") || p.field == 0 && (s.contains('@') || s.contains(':')))
    {
        // Validate before modifying the palette. A URI carrying a password
        // must never become part of normal field text or its undo history.
        match Endpoint::parse(s) {
            Ok(endpoint) => fields(p, &endpoint),
            Err(_) => {
                p.field = 0;
                p.fields[0] = Buffer::new(Rope::new());
                p.sel[0] = Selection::at(0);
                p.note = "Paste an SSH address without a password".into();
            }
        }
        return true;
    }
    if s.contains(['\0', '\r', '\n']) || s.len() + p.fields[p.field].text().len_bytes() > 8192 {
        p.note = "Invalid SSH address".into();
        return true;
    }
    false
}
fn form(p: &Palette) -> anyhow::Result<Endpoint> {
    let strings = p.fields.each_ref().map(|f| f.text().to_string());
    let [host, user, port, dir] = strings.each_ref().map(String::as_str);
    if host.starts_with("ssh://")
        || host.contains('@')
        || host.contains(':') && host.parse::<std::net::Ipv6Addr>().is_err()
    {
        let parsed = Endpoint::parse(host)?;
        let explicit = parsed.port.map(|n| n.to_string()).unwrap_or_default();
        return Endpoint::from_fields([
            &parsed.name,
            if user.is_empty() { &parsed.user } else { user },
            if port.is_empty() { &explicit } else { port },
            if dir.is_empty() {
                parsed.directory.as_deref().unwrap_or_default()
            } else {
                dir
            },
        ]);
    }
    Endpoint::from_fields([host, user, port, dir])
}
impl Violet {
    pub(super) fn remote_form(
        &mut self,
        initial: Option<Endpoint>,
        auth: Auth,
        cx: &mut Context<Self>,
    ) {
        self.dismiss();
        self.remote.ready();
        self.remote.method = auth;
        self.remote.note.clear();
        self.docks.show(Side::Remote);
        if modules::available(violet_modules::Kind::Ssh) {
            self.palette(Kind::Connect, cx);
            if let Some(endpoint) = initial {
                fields(self.palette.as_mut().unwrap(), &endpoint)
            }
        }
        cx.notify();
    }
    pub(super) fn submit_remote(&mut self, cx: &mut Context<Self>) {
        let Some(p) = &mut self.palette else { return };
        if p.kind != Kind::Connect {
            return;
        }
        match form(p) {
            Ok(ep) => self.start_remote(ep, None, cx),
            Err(e) => {
                p.note = e.to_string();
                cx.notify()
            }
        }
    }
    pub(super) fn remote_git(&mut self, root: PathBuf, cx: &mut Context<Self>) {
        let Ok(endpoint) = Endpoint::parse(&ws::display_path(&root)) else {
            return;
        };
        self.start_remote(endpoint, Some(root), cx)
    }
    fn start_remote(&mut self, ep: Endpoint, git: Option<PathBuf>, cx: &mut Context<Self>) {
        if self.remote.attempt.is_some() {
            return;
        }
        self.dismiss();
        self.drag = None;
        self.remote.note.clear();
        self.remote.prior_password = false;
        self.serial += 1;
        let id = self.serial;
        let token = Cancel::default();
        let worker = token.clone();
        let method = self.remote.method;
        let dest = ep.clone();
        let is_git = git.is_some();
        if self.jobs.files(true, true, move |fs, events| {
            if worker.stopped() {
                return;
            }
            let outcome = askpass::run(id, worker.clone(), events, |configure| {
                if let Some(root) = git {
                    let mut cmd = fs.git_transport(&root)?;
                    configure(&mut cmd);
                    ws::git_status_interactive(&root, cmd, &worker).map(ResultItem::Git)
                } else {
                    fs.connect(&dest, method, &worker, configure)
                        .map(ResultItem::Directory)
                }
            });
            let result = outcome.map_err(|e| e.to_string());
            if worker.stopped() && matches!(result, Ok(ResultItem::Directory(_))) {
                fs.disconnect(&dest.authority());
            }
            let _ = events.send_blocking(Event::Connected(id, result));
        }) {
            self.remote.attempt = Some(Attempt {
                id,
                endpoint: ep,
                cancel: token,
                git: is_git,
            });
        } else {
            self.remote.note = "File queue busy".into()
        }
        cx.notify();
    }
    pub(super) fn remote_result(
        &mut self,
        id: u64,
        result: Result<ResultItem, String>,
        cx: &mut Context<Self>,
    ) {
        let Some(attempt) = self.remote.attempt.take_if(|a| a.id == id) else {
            return;
        };
        self.remote.clear_prompt();
        if attempt.cancel.stopped() {
            self.remote.note = "Connection cancelled".into();
            cx.notify();
            return;
        }
        let endpoint = attempt.endpoint.clone();
        match result {
            Ok(ResultItem::Directory((path, children))) => {
                self.remote.lost.remove(&endpoint.authority());
                self.remote.detached.remove(&endpoint.authority());
                self.remote.note.clear();
                let h = self.remote.history.get_or_insert_with(History::read);
                h.remember(&endpoint, self.remote.method);
                self.message = if h.persist().is_err() {
                    "Could not write connection history"
                } else {
                    "Connected"
                }
                .into();
                self.docks.show(Side::Files);
                self.tree_focus = Some(path.clone());
                if !self.roots.contains(&path) {
                    self.roots.push(path.clone())
                }
                if let Some(folder) = self.dirs.insert(
                    path,
                    Folder {
                        token: Cancel::default(),
                        children,
                        loading: false,
                    },
                ) {
                    folder.token.stop()
                }
                self.tree.rebuild(&self.roots, &self.dirs);
            }
            Ok(ResultItem::Git(repo)) => {
                self.repos.insert(repo.root.clone(), repo);
                self.docks.show(Side::Git);
                self.message = "Connected".into()
            }
            Err(e) if attempt.git => {
                self.remote.note = if e == "Git query failed" {
                    "Remote Git unavailable".into()
                } else {
                    e
                };
                self.docks.show(Side::Remote)
            }
            Err(e) => {
                self.remote_form(Some(endpoint), self.remote.method, cx);
                if let Some(p) = &mut self.palette {
                    p.note = e
                }
            }
        }
        cx.notify()
    }
    pub(super) fn detach_remote(&mut self, path: &Path) {
        let Some(host) = ws::host(path) else { return };
        if self.roots.iter().any(|root| ws::host(root) == Some(host)) {
            return;
        }
        self.remote.detached.insert(host.into(), path.to_owned());
        self.release_remote_if_unused(path);
    }
    pub(super) fn release_remote_if_unused(&mut self, path: &Path) {
        let Some(host) = ws::host(path) else { return };
        if !self.remote.detached.contains_key(host) {
            return;
        }
        if self.docs.iter().any(|(p, d)| {
            let source = d.log.as_ref().map_or(p, |log| &log.source);
            ws::host(source) == Some(host)
        }) {
            return;
        }
        let target = host.to_owned();
        if self
            .jobs
            .files(true, true, move |fs, _| fs.disconnect(&target))
        {
            self.repos.retain(|p, _| ws::host(p) != Some(host));
            self.remote.detached.remove(host);
            self.remote.lost.remove(host);
        } else {
            self.remote.note = "File queue busy".into();
        }
    }
    pub(super) fn disconnect_remote(&mut self, server: String) {
        if self
            .docs
            .iter()
            .any(|(path, d)| ws::host(path) == Some(&server) && d.save.is_some())
        {
            self.remote.note = "Saving…".into();
            return;
        }
        let target = server.clone();
        if self
            .jobs
            .files(true, true, move |fs, _| fs.disconnect(&target))
        {
            self.repos.retain(|p, _| ws::host(p) != Some(&server));
            self.remote.lost(server);
        } else {
            self.remote.note = "File queue busy".into()
        }
    }
    pub(super) fn login_key(&mut self, e: &gpui::KeyDownEvent, cx: &mut Context<Self>) -> bool {
        let k = &e.keystroke;
        match k.key.as_str() {
            "escape" => self.remote.cancel(),
            "enter" if self.remote.needs_secret() => self.remote.respond(false),
            "backspace" if self.remote.needs_secret() => {
                self.remote.secret.pop();
                self.remote.note.clear();
            }
            "v" if k.modifiers.control && self.remote.needs_secret() => {
                if let Some(value) = cx.read_from_clipboard().and_then(|i| i.text()) {
                    self.remote.secret_input(&Zeroizing::new(value));
                }
            }
            _ if self.remote.needs_secret()
                && !k.modifiers.control
                && !k.modifiers.alt
                && !k.modifiers.platform =>
            {
                if let Some(ch) = &k.key_char {
                    self.remote.secret_input(ch)
                } else {
                    return false;
                }
            }
            _ => {}
        }
        cx.notify();
        true
    }
}
