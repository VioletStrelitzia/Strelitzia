use super::*;
use crate::archive::zipped;

fn value(sheet: &Sheet, row: usize, col: usize) -> String {
    sheet
        .doc
        .snapshot()
        .unwrap()
        .model
        .value(&sheet.text, Cell { row, col })
        .unwrap()
}

#[test]
fn xlsx_lazy_tabs_exact_values_missing_cache_and_sparse_cells() -> Result<()> {
    let rel=br#"<Relationships><Relationship Id="a" Target="/xl/worksheets/x.xml" Type="rel/worksheet"/><Relationship Type="rel/worksheet" Id="b" Target="worksheets/y.xml"/><Relationship Id="c" Type="rel/worksheet" TargetMode="External" Target="file:///no.xml"/></Relationships>"#;
    let workbook = r#"<workbook xmlns:r="rel"><sheets><sheet name="花朵" r:id="a"/><sheet name="Empty" r:id="b"/><sheet name="skip" r:id="c"/></sheets></workbook>"#;
    let shared =
        r#"<sst><si><r><t>春</t></r><rPh><t>skip</t></rPh><r><t>天, 💧</t></r></si></sst>"#;
    let page = r#"<worksheet><dimension ref="A1:XFD1048576"/><sheetData>
    <row r="1"><c r="A1" t="s"><v>0</v></c><c r="C1"><f>SUM(B1)</f><v>4.5</v></c></row>
    <row r="3"><c r="A3" t="s"><v>0</v></c><c r="B3" t="inlineStr"><is><t>中&amp;英&#10;“A”</t></is></c><c r="C3"><f>A4+5</f></c></row>
    <row r="1048576"><c r="XFD1048576"><v>7</v></c></row>
    </sheetData></worksheet>"#;
    let file = zipped(
        ".xlsx",
        &[
            (
                "xl/worksheets/y.xml",
                b"<worksheet><sheetData/></worksheet>",
            ),
            ("xl/worksheets/x.xml", page.as_bytes()),
            ("xl/sharedStrings.xml", shared.as_bytes()),
            ("xl/_rels/workbook.xml.rels", rel),
            ("xl/workbook.xml", workbook.as_bytes()),
        ],
    )?;
    let before = std::fs::read(file.path())?;
    let book = Workbook::open(file.path(), &|| false)?;
    assert_eq!(book.names, ["花朵", "Empty"]);
    assert_eq!(book.sheet(1, &|| false)?.rows, 0);
    let first = book.sheet(0, &|| false)?;
    assert_eq!((first.rows, first.columns, first.partial), (3, 3, true));
    assert_eq!(value(&first, 0, 0), "春天, 💧");
    assert_eq!(value(&first, 0, 1), "");
    assert_eq!(value(&first, 0, 2), "4.5");
    assert_eq!(first.formula(Cell { row: 0, col: 2 }), Some("SUM(B1)"));
    assert_eq!(value(&first, 2, 1), "中&英\n“A”");
    assert_eq!(value(&first, 2, 2), "=A4+5");
    let only = first.matching_rows(Cell { row: 2, col: 0 }, &|| false)?;
    assert_eq!(only.rows, 2);
    assert_eq!(value(&only, 1, 1), "中&英\n“A”");
    assert_eq!(only.formula(Cell { row: 1, col: 2 }), Some("A4+5"));
    assert!(book.sheet(2, &|| false).is_err());
    assert!(book.sheet(0, &|| true).is_err());
    assert_eq!(std::fs::read(file.path())?, before);
    Ok(())
}

#[test]
fn ods_repeated_cells_and_large_trailing_empty_ranges() -> Result<()> {
    let source = r#"<document><table name="A"><table-row number-rows-repeated="2"><table-cell number-columns-repeated="3"><p>A<s c="3"/>B</p></table-cell><table-cell number-columns-repeated="999999"/></table-row><table-row number-rows-repeated="9000000"><table-cell/></table-row></table>
    <table name="B"><table-row><table-cell date-value="2008-08-08"><p>8/8/08</p></table-cell></table-row></table></document>"#;
    let f = zipped(".ods", &[("content.xml", source.as_bytes())])?;
    let book = Workbook::open(f.path(), &|| false)?;
    let s = book.sheet(0, &|| false)?;
    assert_eq!((s.rows, s.columns, s.partial), (2, 3, false));
    assert_eq!(value(&s, 1, 2), "A   B");
    assert_eq!(value(&book.sheet(1, &|| false)?, 0, 0), "2008-08-08");
    Ok(())
}

fn array(dtype: &str, shape: &str, fortran: bool, data: &[u8]) -> Vec<u8> {
    let mut v = b"\x93NUMPY\x01\x00".to_vec();
    let s = format!(
        "{{'descr':'{}','fortran_order':{},'shape':{}, }}\n",
        dtype,
        if fortran { "True" } else { "False" },
        shape
    );
    v.extend_from_slice(&(s.len() as u16).to_le_bytes());
    v.extend_from_slice(s.as_bytes());
    v.extend_from_slice(data);
    v
}
#[test]
fn npz_column_major_unicode_object_rejection_and_overflow() -> Result<()> {
    let nums = array(">i2", "(2, 2)", true, &[255, 254, 0, 4, 0, 2, 0, 6]);
    let text = array("<U1", "(1,)", false, &('🌱' as u32).to_le_bytes());
    let object = array("|O", "(1,)", false, b"unsafe data");
    let f = zipped(
        ".npz",
        &[
            ("n.npy", &nums),
            ("label.npy", &text),
            ("unsafe.npy", &object),
        ],
    )?;
    let b = Workbook::open(f.path(), &|| false)?;
    assert_eq!(b.names, ["n", "label", "unsafe"]);
    let s = b.sheet(0, &|| false)?;
    assert_eq!(s.text.to_string(), "-2,2\n4,6");
    assert_eq!(value(&b.sheet(1, &|| false)?, 0, 0), "🌱");
    assert!(b.sheet(2, &|| false).is_err());
    for raw in [
        array(">u8", "(18446744073709551615, 2)", false, &[]),
        array("|O", "(5,)", false, b"abcde"),
        array("<u8", "(9,)", false, &[0]),
        array("|u1", "(__import__('os'),)", false, &[0]),
        array("<U-1", "(1,)", false, &[0]),
    ] {
        assert!(numpy::read(raw.as_slice(), raw.len() as u64, &|| false).is_err());
    }
    Ok(())
}

#[test]
fn complete_rows_only_and_quoted_roundtrip() -> Result<()> {
    let mut grid = Grid::default();
    grid.push(2, "a,\"b\"\n🌿")?;
    grid.push(3, "")?;
    assert!(grid.commit());
    assert!(!grid.push(usize::MAX, "overflow")?);
    let sheet = grid.finish(String::new(), &|| false)?;
    assert!(sheet.partial);
    assert_eq!(sheet.rows, 1);
    assert_eq!(value(&sheet, 0, 2), "a,\"b\"\n🌿");
    assert_eq!(value(&sheet, 0, 3), "");
    Ok(())
}

#[test]
fn copy_rectangles_quotes_tabs_and_missing_cells() -> Result<()> {
    let sheet = Sheet::preview(
        "a,b,c\nx,\"a,b\",\"b\tb\"\n1,2\n",
        false,
        false,
        String::new(),
        &|| false,
    )?;
    let a = Cell { row: 1, col: 1 };
    let b = Cell { row: 2, col: 2 };
    assert_eq!(sheet.rectangle(a, b, b',')?.to_string(), "\"a,b\",b\tb\n2,");
    assert_eq!(
        sheet.rectangle(a, b, b'\t')?.to_string(),
        "a,b\t\"b\tb\"\n2\t"
    );
    assert!(sheet.rectangle(b, a, b',').is_err());
    Ok(())
}

#[test]
fn parquet_schema_skips_pages_and_checks_footer() -> Result<()> {
    use std::io::Write;
    let mut file = tempfile::Builder::new().suffix(".parquet").tempfile()?;
    let metadata =
        b"\x15\x02\x19\x2c\x48\x04root\x15\x02\0\x15\x02\x25\x02\x18\x03age\0\x16\x0a\x19\x0c\0";
    file.write_all(b"PAR1")?;
    file.write_all(metadata)?;
    file.write_all(&(metadata.len() as u32).to_le_bytes())?;
    file.write_all(b"PAR1")?;
    let book = Workbook::open(file.path(), &|| false)?;
    let sheet = book.sheet(0, &|| false)?;
    assert_eq!(value(&sheet, 1, 0), "age");
    assert_eq!(value(&sheet, 1, 1), "INT32");
    assert!(sheet.detail.contains("5"));
    file.write_all(b"junk")?;
    assert!(Workbook::open(file.path(), &|| false).is_err());
    Ok(())
}
