use super::*;
use std::io::Write;

fn zipped(ext: &str, members: &[(&str, &[u8])]) -> Result<tempfile::NamedTempFile> {
    let mut file = tempfile::Builder::new().suffix(ext).tempfile()?;
    let mut zip = rawzip::ZipArchiveWriter::new(&mut file);
    for &(name, data) in members {
        let (mut entry, config) = zip
            .new_file(name)
            .compression_method(rawzip::CompressionMethod::DEFLATE)
            .start()?;
        let encoder = flate2::write::DeflateEncoder::new(&mut entry, flate2::Compression::fast());
        let mut writer = config.wrap(encoder);
        writer.write_all(data)?;
        let (encoder, descriptor) = writer.finish()?;
        encoder.finish()?;
        entry.finish(descriptor)?;
    }
    zip.finish()?;
    Ok(file)
}

#[test]
fn spine_not_archive_order_lazy_chapters_toc_links_and_images() -> Result<()> {
    let data = [
        ("META-INF/container.xml", br#"<container><rootfiles><rootfile full-path="OPS/book.opf"/></rootfiles></container>"#.as_slice()),
        ("OPS/text/b.xhtml", b"<html><body><p id='ch'>Second</p></body></html>"),
        ("OPS/book.opf", br#"<package><metadata><title>Example</title></metadata><manifest>
         <item id="b" href="text/b.xhtml"/><item id="a" href="text/a%20A.xhtml"/>
         <item id="nav" href="nav.xhtml" properties="nav"/><item id="c" href="broken"/>
         </manifest><spine><itemref idref="a"/><itemref idref="b"/><itemref idref="c"/></spine></package>"#),
        ("OPS/nav.xhtml", "<html xmlns:epub='http://www.idpf.org/2007/ops'><nav epub:type='toc'><ol><li><a href='text/a%20A.xhtml'>甲</a><ol><li><a href='text/b.xhtml#ch'>乙</a></li></ol></li></ol></nav></html>".as_bytes()),
        ("OPS/text/a A.xhtml", "<!DOCTYPE html><html><head><title>hidden</title></head><body><h1>第一章</h1><p>中文 <b>🍊</b> <a href='b.xhtml#ch'>Next</a><script>bad()</script></p><img src='../a.png'/><p>![no](/private)</p></body></html>".as_bytes()),
        ("OPS/a.png", b"embedded"),
        ("OPS/broken", b"not xml"),
    ];
    let f = zipped(".ePub", &data)?;
    let b = Book::open(f.path())?;
    assert_eq!(b.title, "Example");
    assert_eq!(b.sections(), 3);
    assert_eq!(b.contents[1].label, "乙");
    assert_eq!(b.contents[1].depth, 1);
    assert_eq!(b.contents[1].section, 1);
    let a = b.chapter(0)?;
    assert_eq!(a.text, "第一章\n中文 🍊 Next\n\u{fffc}\n![no](/private)");
    let row = |line| a.view.line(&a.text, line, crate::Mode::Reading, None, 0);
    assert_eq!(row(0).row.heading, 1);
    assert_eq!(
        row(1).row.marks.last().unwrap().link.as_deref(),
        Some("1:ch")
    );
    let projection = row(2);
    let (_, crate::Media::BookImage { key, index }) = projection.objects().next().unwrap() else {
        panic!()
    };
    assert_eq!(*key, b.key());
    assert_eq!(b.image(*index as usize)?, b"embedded");
    assert_eq!(row(3).objects().len(), 0);
    assert_eq!(b.chapter(1)?.offset("ch"), Some(0));
    assert!(b.chapter(2).is_err());
    assert!(b.chapter(3).is_err());
    Ok(())
}

#[test]
fn ncx_utf16_and_confined_resource_references() -> Result<()> {
    let source = "\u{feff}<html><body><h1>旧版</h1><p id='a'>锚点</p><a href='https://example.org'>不访问</a><img src='../../outside.png' alt='替代文字'/></body></html>";
    let utf16 = source
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect::<Vec<_>>();
    let data = [
        ("META-INF/container.xml", b"<container><rootfile full-path='package.opf'/></container>".as_slice()),
        ("package.opf", b"<package><manifest><item id='c' href='text/ch1.xhtml'/><item id='toc' href='nav.ncx'/></manifest><spine toc='toc'><itemref idref='c'/></spine></package>"),
        ("nav.ncx", b"<ncx><navMap><navPoint><navLabel><text>Chapter</text></navLabel><content src='text/ch1.xhtml#a'/></navPoint></navMap></ncx>"),
        ("text/ch1.xhtml", utf16.as_slice()),
    ];
    let file = zipped(".epub", &data)?;
    let book = Book::open(file.path())?;
    let c = book.chapter(0)?;
    assert_eq!(book.contents[0].label, "Chapter");
    assert_eq!(c.offset(&book.contents[0].fragment), Some("旧版\n".len()));
    assert_eq!(c.text, "旧版\n锚点\n不访问替代文字");
    let row = c.view.line(&c.text, 2, crate::Mode::Reading, None, 0);
    assert!(
        row.row
            .marks
            .iter()
            .all(|m| m.link.is_none() && m.media.is_none())
    );
    Ok(())
}

#[test]
fn fictionbook_comics_and_member_limits() -> Result<()> {
    let fb = "<FictionBook><description><title-info><book-title>书</book-title></title-info></description><body><section><title><p>序</p></title><p>Hello&nbsp;世界</p></section></body></FictionBook>";
    let f = zipped(".fb2.zip", &[("book.fb2", fb.as_bytes())])?;
    let b = Book::open(f.path())?;
    assert_eq!(b.title, "书");
    assert_eq!(b.contents[0].label, "序");
    assert_eq!(b.chapter(0)?.text, "序\nHello\u{a0}世界");
    let cbz = zipped(
        ".cbz",
        &[
            ("10.jpg", b"big"),
            ("2.jpg", b"small"),
            ("script.js", b"ignored"),
        ],
    )?;
    let b = Book::open(cbz.path())?;
    assert_eq!(b.contents[0].label, "2.jpg");
    assert_eq!(b.sections(), 2);
    let z = Archive::open(File::open(cbz.path())?)?;
    assert!(z.read(0, 2).is_err());
    assert!(z.read(100, 4).is_err());
    for path in [
        "../../secret",
        "%2e%2e/%2e%2e/out",
        "/etc",
        "C:/file",
        "https://a",
        "x%00y",
        "..\\..\\a",
    ] {
        assert!(resolve("ops/file", path).is_none(), "{path}");
    }
    // The ZIP writer normalizes paths on write. Patch both raw filename fields.
    let invalid = zipped(".cbz", &[("xx/file.jpg", b"no")])?;
    let mut bytes = std::fs::read(invalid.path())?;
    for index in 0..bytes.len() - 10 {
        if bytes[index..].starts_with(b"xx/file.jpg") {
            bytes[index..index + 2].copy_from_slice(b"..");
        }
    }
    std::fs::write(invalid.path(), bytes)?;
    assert!(Book::open(invalid.path()).is_err());
    assert!(xml_text(b"<!DOCTYPE test [<!ENTITY a 'x'>]>".to_vec()).is_err());
    Ok(())
}
