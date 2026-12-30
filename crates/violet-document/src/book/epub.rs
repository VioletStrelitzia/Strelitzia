//! Publication order comes from OPF spine, independently of ZIP and TOC order.
use super::*;

const META_LIMIT: u64 = 2 << 20;

pub(super) fn open(zip: Archive, fallback: &str) -> Result<Book> {
    let container = zip
        .index("META-INF/container.xml")
        .context("Missing EPUB container")?;
    let container = xml_text(zip.read(container, 128 << 10)?)?;
    let container = parse(&container)?;
    let package = container
        .descendants()
        .filter(|n| n.has_tag_name("rootfile"))
        .filter_map(|n| n.attribute("full-path"))
        .find_map(|href| zip.index(href).or_else(|| zip.index(&resolve("", href)?)))
        .context("Missing EPUB package")?;
    let name = zip.name(package);
    let xml = xml_text(zip.read(package, META_LIMIT)?)?;
    let doc = parse(&xml)?;
    let root = doc.root_element();
    let title = root
        .children()
        .find(|n| n.has_tag_name("metadata"))
        .and_then(|meta| meta.children().find(|n| n.has_tag_name("title")))
        .map(label)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| fallback.into());
    let manifest = root
        .children()
        .find(|n| n.has_tag_name("manifest"))
        .context("Missing EPUB manifest")?;
    let spine = root
        .children()
        .find(|n| n.has_tag_name("spine"))
        .context("Missing EPUB reading order")?;
    let mut entries = HashMap::new();
    let (mut nav, mut ncx) = (None, None);
    for item in manifest.children().filter(|n| n.has_tag_name("item")) {
        let (Some(id), Some(href)) = (item.attribute("id"), item.attribute("href")) else {
            continue;
        };
        let Some(member) = resolve(name, href).and_then(|s| zip.index(&s)) else {
            continue;
        };
        if item
            .attribute("properties")
            .is_some_and(|p| p.split_ascii_whitespace().any(|p| p == "nav"))
        {
            nav = Some(member);
        }
        if spine.attribute("toc") == Some(id)
            || item.attribute("media-type") == Some("application/x-dtbncx+xml")
        {
            ncx = Some(member);
        }
        entries.insert(id, member);
    }
    let mut order = Vec::new();
    let mut positions = HashMap::new();
    for item in spine.children().filter(|n| n.has_tag_name("itemref")) {
        let Some(&member) = item.attribute("idref").and_then(|id| entries.get(id)) else {
            if item.attribute("linear") == Some("no") {
                continue;
            }
            bail!("Missing or external EPUB chapter");
        };
        ensure!(order.len() < MAX_SECTIONS, "Too many chapters");
        positions.entry(member).or_insert(order.len());
        order.push(member);
    }
    ensure!(!order.is_empty(), "Empty EPUB");
    let mut contents = Vec::new();
    for (member, modern) in [(nav, true), (ncx, false)] {
        if let Some(index) = member
            && let Ok(toc) = navigation(&zip, index, modern, &positions)
            && !toc.is_empty()
        {
            contents = toc;
            break;
        }
    }
    if contents.is_empty() {
        contents = order
            .iter()
            .enumerate()
            .map(|(section, &id)| {
                let name = zip.name(id).rsplit('/').next().unwrap_or_default();
                Toc {
                    label: name
                        .rsplit_once('.')
                        .map_or(name, |(stem, _)| stem)
                        .chars()
                        .take(160)
                        .collect(),
                    section,
                    depth: 0,
                    fragment: String::new(),
                    offset: 0,
                }
            })
            .collect();
    }
    Ok(Book::paged(zip, order, positions, title, "EPUB", contents))
}

fn navigation(
    zip: &Archive,
    member: usize,
    modern: bool,
    positions: &HashMap<usize, usize>,
) -> Result<Vec<Toc>> {
    let xml = xml_text(zip.read(member, META_LIMIT)?)?;
    let doc = parse(&xml)?;
    let node = if modern {
        let mut navs = doc.descendants().filter(|n| n.has_tag_name("nav"));
        navs.clone()
            .find(|n| {
                flow::attribute(*n, "type")
                    .is_some_and(|v| v.split_ascii_whitespace().any(|p| p == "toc"))
                    || n.attribute("role") == Some("doc-toc")
            })
            .or_else(|| navs.next())
    } else {
        doc.descendants().find(|n| n.has_tag_name("navMap"))
    }
    .context("No table of contents")?;
    let mut toc = vec![];
    let tag = if modern { "a" } else { "navPoint" };
    let parent = if modern { "ol" } else { "navPoint" };
    for item in node.descendants().filter(|n| n.has_tag_name(tag)) {
        let (target, title) = if modern {
            (item.attribute("href"), Some(item))
        } else {
            (
                item.children()
                    .find(|n| n.has_tag_name("content"))
                    .and_then(|n| n.attribute("src")),
                item.children().find(|n| n.has_tag_name("navLabel")),
            )
        };
        let Some((section, fragment)) =
            target.and_then(|s| destination(zip, positions, zip.name(member), s))
        else {
            continue;
        };
        let Some(label) = title.map(label).filter(|s| !s.is_empty()) else {
            continue;
        };
        let depth = item
            .ancestors()
            .take(64)
            .filter(|n| n.has_tag_name(parent))
            .count()
            .saturating_sub(1)
            .min(8) as u8;
        toc.push(Toc {
            section,
            fragment,
            label,
            offset: 0,
            depth,
        });
        if toc.len() == MAX_SECTIONS {
            break;
        }
    }
    toc.sort_by_key(|item| item.section);
    Ok(toc)
}
