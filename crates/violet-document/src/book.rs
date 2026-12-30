//! Read-only book model. Archive metadata stays resident. Text and images are
//! requested separately, so visiting a chapter never expands the whole EPUB.
mod epub;
mod flow;
mod palm;
#[cfg(test)]
mod tests;

use super::Document;
use crate::archive::{Archive, decode, resolve};
use anyhow::{Context, Result, bail, ensure};
use base64::prelude::*;
use roxmltree::{Document as Xml, Node, ParsingOptions};
use std::{collections::HashMap, fs::File, io::Read, path::Path, sync::Arc};
use violet_core::Rope;

const CHAPTER_LIMIT: u64 = 8 << 20;
const IMAGE_LIMIT: u64 = 16 << 20;
const FICTION_LIMIT: u64 = 16 << 20;
const MAX_SECTIONS: usize = 8192;

#[derive(Clone)]
pub struct Chapter {
    pub text: Rope,
    pub view: Arc<Document>,
    anchors: Arc<HashMap<String, usize>>,
}

impl Chapter {
    pub fn offset(&self, id: &str) -> Option<usize> {
        self.anchors
            .get(id)
            .map(|p| (*p).min(self.text.len_bytes()))
    }
}

#[derive(Clone)]
pub struct Toc {
    pub label: String,
    pub section: usize,
    pub depth: u8,
    pub fragment: String,
    pub offset: usize,
}

enum Source {
    Palm(Box<palm::Palm>),
    Paged {
        zip: Archive,
        spine: Vec<usize>,
        positions: HashMap<usize, usize>,
    },
    Fiction {
        chapter: Chapter,
        images: Vec<Box<str>>,
    },
}

pub struct Book {
    pub id: [u8; 32],
    pub title: String,
    pub format: &'static str,
    pub contents: Vec<Toc>,
    source: Source,
}

pub fn supported(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    ["epub", "cbz", "fb2", "fbz", "mobi", "prc", "azw", "azw3"]
        .iter()
        .any(|s| ext.eq_ignore_ascii_case(s))
        || (ext.eq_ignore_ascii_case("zip")
            && path
                .file_stem()
                .and_then(|p| Path::new(p).extension())
                .is_some_and(|s| s.eq_ignore_ascii_case("fb2")))
}

/// .pdb is also widely used for plain-text protein structures. Probe this
/// ambiguous extension only on the file queue, never in the file tree.
pub fn is_palm_text(path: &Path) -> bool {
    if !path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("pdb"))
        || !path.is_file()
    {
        return false;
    }
    let mut header = [0u8; 68];
    File::open(path)
        .and_then(|mut f| f.read_exact(&mut header))
        .is_ok()
        && matches!(&header[60..], b"TEXtREAd" | b"BOOKMOBI")
}
impl Book {
    pub fn open(path: &Path) -> Result<Self> {
        ensure!(
            supported(path) || is_palm_text(path),
            "Unsupported book format"
        );
        ensure!(path.is_file(), "Select a local book");
        let file = File::open(path)?;
        ensure!(file.metadata()?.is_file(), "Select a local book");
        let fallback = path.file_stem().unwrap_or_default().to_string_lossy();
        let ext = path
            .extension()
            .unwrap()
            .to_string_lossy()
            .to_ascii_lowercase();
        if matches!(ext.as_str(), "mobi" | "prc" | "azw" | "azw3" | "pdb") {
            return palm::open(file, &fallback);
        }
        if ext == "fb2" {
            let mut xml = Vec::new();
            file.take(FICTION_LIMIT + 1).read_to_end(&mut xml)?;
            ensure!(xml.len() as u64 <= FICTION_LIMIT, "FictionBook too large");
            return fiction(xml, &fallback);
        }
        let zip = Archive::open(file)?;
        match ext.as_str() {
            "epub" => epub::open(zip, &fallback),
            "cbz" => {
                let mut pages: Vec<_> = zip
                    .names()
                    .filter(|(_, p)| {
                        is_image(p)
                            && !p
                                .split('/')
                                .any(|name| name.starts_with('.') || name == "__MACOSX")
                    })
                    .map(|(i, _)| i)
                    .collect();
                ensure!(
                    (1..=MAX_SECTIONS).contains(&pages.len()),
                    "Invalid comic page count"
                );
                pages.sort_unstable_by(|a, b| natural(zip.name(*a), zip.name(*b)));
                let contents = pages
                    .iter()
                    .enumerate()
                    .map(|(i, id)| Toc {
                        label: zip.name(*id).chars().take(150).collect(),
                        section: i,
                        depth: 0,
                        fragment: String::new(),
                        offset: 0,
                    })
                    .collect();
                Ok(Self::paged(
                    zip,
                    pages,
                    HashMap::new(),
                    fallback.into_owned(),
                    "CBZ",
                    contents,
                ))
            }
            "fbz" | "zip" => {
                let mut books = zip
                    .names()
                    .filter(|(_, n)| n.to_ascii_lowercase().ends_with(".fb2"));
                let first = books.next().context("Missing FictionBook")?.0;
                ensure!(
                    books.next().is_none(),
                    "Choose an archive with one FictionBook"
                );
                fiction(zip.read(first, FICTION_LIMIT)?, &fallback)
            }
            _ => bail!("Unsupported book format"),
        }
    }

    fn paged(
        zip: Archive,
        spine: Vec<usize>,
        positions: HashMap<usize, usize>,
        title: String,
        format: &'static str,
        contents: Vec<Toc>,
    ) -> Self {
        Self {
            id: zip.id,
            title,
            format,
            contents,
            source: Source::Paged {
                zip,
                spine,
                positions,
            },
        }
    }

    /// The active chapter's text, document rows and decoded images have
    /// separate owners in the memory ledger. Count only retained metadata here.
    pub fn index_bytes(&self) -> usize {
        let toc = self.contents.capacity() * size_of::<Toc>()
            + self
                .contents
                .iter()
                .map(|e| e.label.capacity() + e.fragment.capacity())
                .sum::<usize>();
        toc + match &self.source {
            Source::Palm(book) => book.bytes(),
            Source::Paged {
                zip,
                spine,
                positions,
            } => {
                zip.storage_bytes()
                    + spine.capacity() * size_of::<usize>()
                    + positions.capacity() * size_of::<(usize, usize)>()
            }
            Source::Fiction { images, .. } => {
                images.capacity() * size_of::<Box<str>>()
                    + images.iter().map(|image| image.len()).sum::<usize>()
            }
        }
    }
    pub fn sections(&self) -> usize {
        match &self.source {
            Source::Paged { spine, .. } => spine.len(),
            Source::Fiction { .. } => 1,
            Source::Palm(book) => book.count(),
        }
    }
    pub fn key(&self) -> u64 {
        key(&self.id)
    }
    pub fn size_hint(&self, section: usize) -> u64 {
        match &self.source {
            Source::Paged { zip, spine, .. } => spine.get(section).map_or(0, |&id| zip.length(id)),
            Source::Fiction { chapter, .. } => chapter.text.len_bytes() as u64,
            Source::Palm(book) => book.size(section),
        }
    }

    pub fn chapter(&self, index: usize) -> Result<Chapter> {
        ensure!(index < self.sections(), "No such chapter");
        let (zip, spine, positions) = match &self.source {
            Source::Paged {
                zip,
                spine,
                positions,
            } => (zip, spine, positions),
            Source::Fiction { chapter, .. } => return Ok(chapter.clone()),
            Source::Palm(book) => return book.chapter(self.key(), index),
        };
        let member = spine[index];
        let name = zip.name(member);
        if self.format == "CBZ" || is_image(name) {
            return Ok(flow::comic(self.key(), member));
        }
        let xml = xml_text(zip.read(member, CHAPTER_LIMIT)?)?;
        let doc = parse(&xml)?;
        let body = doc
            .descendants()
            .find(|n| n.has_tag_name("body"))
            .unwrap_or_else(|| doc.root_element());
        let image = |href: &str| {
            let path = resolve(name, href)?;
            if is_image(&path) {
                zip.index(&path)
            } else {
                None
            }
        };
        let link = |href: &str| {
            let (target, fragment) = destination(zip, positions, name, href)?;
            Some(format!("{target}:{fragment}"))
        };
        flow::read(
            std::iter::once(body),
            flow::Resolver {
                image: &image,
                link: &link,
                key: self.key(),
            },
        )
    }

    pub fn image(&self, index: usize) -> Result<Vec<u8>> {
        match &self.source {
            Source::Paged { zip, .. } => zip.read(index, IMAGE_LIMIT),
            Source::Palm(book) => book.image(index),
            Source::Fiction { images, .. } => {
                let data = images.get(index).context("Missing image")?;
                Ok(BASE64_STANDARD.decode(data.as_bytes())?)
            }
        }
    }
}

fn key(id: &[u8; 32]) -> u64 {
    u64::from_le_bytes(id[..8].try_into().unwrap())
}

fn is_image(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(_, ext)| {
        ["jpg", "jpeg", "png", "webp", "gif"]
            .iter()
            .any(|e| ext.eq_ignore_ascii_case(e))
    })
}

fn destination(
    zip: &Archive,
    positions: &HashMap<usize, usize>,
    base: &str,
    href: &str,
) -> Option<(usize, String)> {
    if href.len() > 2048 {
        return None;
    }
    let (target, fragment) = href.split_once('#').unwrap_or((href, ""));
    let path = if target.is_empty() {
        base.to_owned()
    } else {
        resolve(base, target)?
    };
    Some((
        *positions.get(&zip.index(&path)?)?,
        decode(fragment)?.into_owned(),
    ))
}

fn xml_text(data: Vec<u8>) -> Result<String> {
    let mut input = if data.starts_with(&[0xff, 0xfe]) || data.starts_with(&[0xfe, 0xff]) {
        ensure!(data.len().is_multiple_of(2), "Truncated UTF-16");
        let endian = if data[0] == 0xff {
            u16::from_le_bytes
        } else {
            u16::from_be_bytes
        };
        char::decode_utf16(data[2..].as_chunks::<2>().0.iter().copied().map(endian))
            .collect::<Result<String, _>>()?
    } else {
        String::from_utf8(data).context("Book text must be UTF-8 or UTF-16")?
    };
    // Strip plain EPUB 2 public identifiers without enabling DTD resolution.
    if let Some(start) = input.find("<!DOCTYPE") {
        let end = start + input[start..].find('>').context("Invalid book DOCTYPE")? + 1;
        ensure!(
            !input[start..end].contains('['),
            "Book entity declarations are not supported"
        );
        input.replace_range(start..end, "");
    }
    for (entity, replacement) in [
        ("&nbsp;", "\u{a0}"),
        ("&mdash;", "—"),
        ("&ndash;", "–"),
        ("&ldquo;", "“"),
        ("&rdquo;", "”"),
        ("&lsquo;", "‘"),
        ("&rsquo;", "’"),
        ("&hellip;", "…"),
        ("&copy;", "©"),
        ("&shy;", "\u{ad}"),
        ("&emsp;", "\u{2003}"),
    ] {
        if input.contains(entity) {
            input = input.replace(entity, replacement);
        }
    }
    Ok(input)
}

fn parse(text: &str) -> Result<Xml<'_>> {
    Ok(Xml::parse_with_options(
        text,
        ParsingOptions {
            nodes_limit: 160_000,
            ..Default::default()
        },
    )?)
}

fn label(node: Node<'_, '_>) -> String {
    node.descendants()
        .filter(Node::is_text)
        .flat_map(|n| n.text().unwrap_or_default().chars())
        .take(200)
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn fiction(data: Vec<u8>, fallback: &str) -> Result<Book> {
    let id = *blake3::hash(&data).as_bytes();
    let xml = xml_text(data)?;
    let doc = parse(&xml)?;
    let root = doc.root_element();
    ensure!(root.has_tag_name("FictionBook"), "Invalid FictionBook");
    let title = root
        .descendants()
        .find(|n| n.has_tag_name("book-title"))
        .map(label)
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| fallback.into());
    let mut images = vec![];
    let mut by_name = HashMap::new();
    for entry in root.children().filter(|n| n.has_tag_name("binary")) {
        if let (Some(id), Some(data)) = (entry.attribute("id"), entry.text()) {
            by_name.insert(id, images.len());
            images.push(
                data.chars()
                    .filter(|c| !c.is_ascii_whitespace())
                    .collect::<String>()
                    .into_boxed_str(),
            );
        }
    }
    let image = |href: &str| by_name.get(href.strip_prefix('#')?).copied();
    let link = |href: &str| Some(format!("0:{}", href.strip_prefix('#')?));
    let chapter = flow::read(
        root.children().filter(|n| n.has_tag_name("body")),
        flow::Resolver {
            image: &image,
            link: &link,
            key: key(&id),
        },
    )?;
    ensure!(chapter.text.len_bytes() != 0, "Empty FictionBook");
    let contents = flow::headings(&chapter);
    Ok(Book {
        id,
        title,
        format: "FB2",
        contents,
        source: Source::Fiction { chapter, images },
    })
}

fn natural(mut a: &str, mut b: &str) -> std::cmp::Ordering {
    while let (Some(&l), Some(&r)) = (a.as_bytes().first(), b.as_bytes().first()) {
        if l.is_ascii_digit() && r.is_ascii_digit() {
            let split = |s: &str| s.bytes().take_while(u8::is_ascii_digit).count();
            let (v, left) = a.split_at(split(a));
            let (w, right) = b.split_at(split(b));
            let v = v.trim_start_matches('0');
            let w = w.trim_start_matches('0');
            let cmp = v.len().cmp(&w.len()).then(v.cmp(w));
            if !cmp.is_eq() {
                return cmp;
            }
            a = left;
            b = right;
        } else {
            let mut x = a.chars();
            let mut y = b.chars();
            let cmp = x.next().cmp(&y.next());
            if !cmp.is_eq() {
                return cmp;
            }
            a = x.as_str();
            b = y.as_str();
        }
    }
    a.len().cmp(&b.len())
}
