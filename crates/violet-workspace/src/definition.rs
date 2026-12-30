//! Explicit, short-lived LSP definition lookup. No project configuration,
//! automatic servers, workspace edits or non-file destinations.
use super::*;
use anyhow::{Context, bail};
use serde_json::{Value, json};
use std::{io, process::Stdio, time::Duration};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::{ChildStdin, ChildStdout};
use url::Url;
use violet_core::{Rope, from_utf16, line_range, to_utf16};

pub struct Definition<'a> {
    pub server: &'a Path,
    pub args: &'a [String],
    pub root: &'a Path,
    pub file: &'a Path,
    pub language: &'a str,
    pub text: &'a Rope,
    pub position: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub path: PathBuf,
    pub line: usize,
    pub character: usize,
}

impl Target {
    pub fn byte(&self, text: &Rope) -> Option<usize> {
        if self.line >= text.len_lines() {
            return None;
        }
        let range = line_range(text, self.line);
        let at = to_utf16(text, range.start).checked_add(self.character)?;
        let byte = from_utf16(text, at);
        (byte <= range.end && to_utf16(text, byte) == at).then_some(byte)
    }
}

fn file_uri(path: &Path) -> Result<String> {
    Ok(Url::from_file_path(path)
        .map_err(|_| anyhow::anyhow!("Local workspace required"))?
        .to_string())
}
fn parse(result: &Value, root: &Path) -> Vec<Target> {
    let candidates = match result.as_array() {
        Some(v) => v.as_slice(),
        None => std::slice::from_ref(result),
    };
    candidates
        .iter()
        .take(64)
        .filter_map(|v| {
            let url = Url::parse(v.get("uri").or_else(|| v.get("targetUri"))?.as_str()?).ok()?;
            if url.scheme() != "file" || url.host_str().is_some() {
                return None;
            }
            let path = canonicalize(&url.to_file_path().ok()?).ok()?;
            if !path.starts_with(root) || !path.is_file() {
                return None;
            }
            let pos = v
                .pointer("/range/start")
                .or_else(|| v.pointer("/targetSelectionRange/start"))?;
            Some(Target {
                path,
                line: usize::try_from(pos.get("line")?.as_u64()?).ok()?,
                character: usize::try_from(pos.get("character")?.as_u64()?).ok()?,
            })
        })
        .collect()
}

struct Rpc {
    input: ChildStdin,
    output: BufReader<ChildStdout>,
    remaining: usize,
}
impl Rpc {
    async fn send(&mut self, value: Value) -> Result<()> {
        let data = serde_json::to_vec(&value)?;
        let head = format!("Content-Length: {}\r\n\r\n", data.len());
        self.input.write_all(head.as_bytes()).await?;
        self.input.write_all(&data).await?;
        self.input.flush().await?;
        Ok(())
    }
    async fn read(&mut self) -> Result<Value> {
        let mut header = String::new();
        let mut length = None;
        for _ in 0..16 {
            header.clear();
            let n = (&mut self.output).take(4097).read_line(&mut header).await?;
            ensure!((1..=4096).contains(&n), "Missing or excessive LSP header");
            if header.trim().is_empty() {
                let n: usize = length.context("Missing LSP message length")?;
                ensure!(
                    n <= 4 << 20 && n <= self.remaining,
                    "LSP output exceeds limit"
                );
                self.remaining -= n;
                let mut buf = vec![0; n];
                self.output.read_exact(&mut buf).await?;
                return Ok(serde_json::from_slice(&buf)?);
            }
            if let Some((k, v)) = header.split_once(':')
                && k.eq_ignore_ascii_case("Content-Length")
            {
                length = Some(v.trim().parse()?)
            }
        }
        bail!("Too many LSP headers")
    }
    async fn response(&mut self, id: u32) -> Result<Value> {
        for _ in 0..512 {
            let mut v = self.read().await?;
            if let Some(method) = v.get("method").and_then(Value::as_str) {
                if let Some(rid) = v.get("id") {
                    let reply = match method {
                        "workspace/configuration" => {
                            let n = v
                                .pointer("/params/items")
                                .and_then(Value::as_array)
                                .map_or(0, |a| a.len().min(256));
                            json!({"id":rid,"jsonrpc":"2.0","result":vec![Value::Null;n]})
                        }
                        _ => {
                            json!({"id":rid,"jsonrpc":"2.0","error":{"code":-32601,"message":"Unsupported request"}})
                        }
                    };
                    self.send(reply).await?;
                }
                continue;
            }
            if v["id"] == id {
                ensure!(
                    v.get("error").is_none(),
                    "Language server rejected the request"
                );
                return Ok(v["result"].take());
            }
        }
        bail!("Too many language server notifications")
    }
    async fn request(&mut self, q: &Definition<'_>) -> Result<Vec<Target>> {
        self.send(
            json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{
                "processId":std::process::id(),"rootUri":file_uri(q.root)?,
                "capabilities":{"general":{"positionEncodings":["utf-16"]}}
            }}),
        )
        .await?;
        let init = self.response(1).await?;
        ensure!(
            init.pointer("/capabilities/positionEncoding")
                .is_none_or(|enc| enc == "utf-16"),
            "Unsupported position encoding"
        );
        self.send(json!({"jsonrpc":"2.0","method":"initialized","params":{}}))
            .await?;
        let uri = file_uri(q.file)?;
        self.send(json!({"jsonrpc":"2.0","method":"textDocument/didOpen","params":{
            "textDocument":{"uri":uri,"languageId":q.language,"version":1,"text":q.text.to_string()}}})).await?;
        let line = q.text.byte_to_line(q.position);
        let column = to_utf16(q.text, q.position) - to_utf16(q.text, q.text.line_to_byte(line));
        self.send(
            json!({"jsonrpc":"2.0","id":2,"method":"textDocument/definition","params":{
            "textDocument":{"uri":uri},"position":{"line":line,"character":column}}}),
        )
        .await?;
        let hits = parse(&self.response(2).await?, q.root);
        let _ = tokio::time::timeout(Duration::from_millis(400), async {
            self.send(json!({"jsonrpc":"2.0","id":3,"method":"shutdown","params":null}))
                .await?;
            self.response(3).await?;
            self.send(json!({"jsonrpc":"2.0","method":"exit","params":null}))
                .await
        })
        .await;
        Ok(hits)
    }
}

pub fn lookup(q: Definition<'_>, stop: &Cancel) -> Result<Vec<Target>> {
    ensure!(
        q.server.is_absolute() && q.server.is_file(),
        "Configure an absolute language server executable"
    );
    ensure!(
        q.root.is_absolute() && q.file.starts_with(q.root) && q.text.len_bytes() <= 2 << 20,
        "Select a local source file up to 2 MiB"
    );
    ensure!(!stop.stopped(), "Cancelled");
    let mut cmd = Command::new(q.server);
    cmd.args(q.args)
        .current_dir(q.root)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    platform::background(&mut cmd);
    tokio::runtime::Builder::new_current_thread().enable_all().build()?.block_on(async{
        let mut child=tokio::process::Command::from(cmd).kill_on_drop(true).spawn()?;
        let mut rpc=Rpc{input:child.stdin.take().context("No language server input")?,
            output:BufReader::new(child.stdout.take().context("No language server output")?),remaining:16<<20};
        let result=tokio::select!{
            r=tokio::time::timeout(Duration::from_secs(15),rpc.request(&q))=>r.context("Language server timed out")?,
            _=async{while !stop.stopped(){tokio::time::sleep(Duration::from_millis(40)).await}}=>Err(io::Error::new(io::ErrorKind::Interrupted,"Cancelled").into()),
        };
        drop(rpc);
        if tokio::time::timeout(Duration::from_millis(250),child.wait()).await.is_err(){let _=child.kill().await;}
        result
    })
}

#[test]
fn local_destinations_only_and_utf16_boundaries() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = canonicalize(dir.path())?;
    let file = root.join("名 字.rs");
    fs::write(&file, "𠀀id")?;
    let pos = json!({"start":{"line":0,"character":2}});
    let hits = parse(
        &json!([{"uri":"https://example.invalid/a","range":pos},
        {"uri":file_uri(&std::env::current_exe()?)?,"range":pos},
        {"targetUri":file_uri(&file)?,"targetSelectionRange":pos}]),
        &root,
    );
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].byte(&Rope::from_str("𠀀id")), Some(4));
    let mut middle = hits[0].clone();
    middle.character = 1;
    assert_eq!(middle.byte(&Rope::from_str("𠀀id")), None);
    Ok(())
}
