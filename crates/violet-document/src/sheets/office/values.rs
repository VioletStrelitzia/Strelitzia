//! Dates in Excel are serials. Recognise common date/time styles, but
//! leave custom numeric formats as numbers. We do not evaluate expressions.
use super::*;

#[derive(Default, Clone, Copy)]
enum Style {
    #[default]
    Raw,
    Date,
    Time,
    DateTime,
}
#[derive(Default)]
pub(super) struct Styles {
    types: Vec<Style>,
    epoch1904: bool,
}
impl Styles {
    pub(super) fn load(zip: &Archive, epoch1904: bool) -> Result<Self> {
        let Some(member) = zip.index("xl/styles.xml") else {
            return Ok(Self::default());
        };
        let raw = zip.read(member, META)?;
        let styles = xml(&raw)?;
        let mut custom = HashMap::new();
        for fmt in styles.descendants().filter(|n| n.has_tag_name("numFmt")) {
            if let Some(id) = fmt
                .attribute("numFmtId")
                .and_then(|s| s.parse::<u32>().ok())
                && let Some(code) = fmt.attribute("formatCode")
            {
                let mut quote = false;
                let mut bracket = false;
                let mut escape = false;
                let mut date = false;
                let mut time = false;
                for c in code.chars() {
                    if escape {
                        escape = false;
                        continue;
                    }
                    match c.to_ascii_lowercase() {
                        '\\' | '_' | '*' => escape = true,
                        '"' => quote = !quote,
                        '[' if !quote => bracket = true,
                        ']' if !quote => bracket = false,
                        _ if quote || bracket => continue,
                        'y' | 'd' => date = true,
                        'h' | 's' => time = true,
                        ';' => break,
                        _ => (),
                    }
                }
                custom.insert(
                    id,
                    match (date, time) {
                        (true, true) => Style::DateTime,
                        (true, _) => Style::Date,
                        (_, true) => Style::Time,
                        _ => Style::Raw,
                    },
                );
            }
        }
        let types = styles
            .descendants()
            .find(|n| n.has_tag_name("cellXfs"))
            .into_iter()
            .flat_map(|n| n.children())
            .filter(|n| n.has_tag_name("xf"))
            .map(|n| {
                let id = n
                    .attribute("numFmtId")
                    .and_then(|s| s.parse().ok())
                    .unwrap_or(0u32);
                match id {
                    14..=17 | 27..=36 | 50..=58 => Style::Date,
                    18..=21 | 45 | 47 => Style::Time,
                    22 => Style::DateTime,
                    _ => custom.get(&id).copied().unwrap_or_default(),
                }
            })
            .collect();
        Ok(Self { types, epoch1904 })
    }
    pub(super) fn bytes(&self) -> usize {
        self.types.capacity() * size_of::<Style>()
    }
    pub(super) fn format<'a>(&self, i: usize, raw: &'a str, buf: &'a mut [u8; 19]) -> &'a str {
        let style = self.types.get(i).copied().unwrap_or_default();
        if matches!(style, Style::Raw) {
            return raw;
        }
        serial::display(
            raw,
            self.epoch1904,
            !matches!(style, Style::Time),
            !matches!(style, Style::Date),
            buf,
        )
    }
}

#[test]
fn excel_date_epochs_and_fractional_days() {
    let mut values = Styles {
        types: vec![Style::DateTime, Style::Date],
        epoch1904: false,
    };
    let mut buf = [0; 19];
    assert_eq!(values.format(0, "1.5", &mut buf), "1900-01-01 12:00:00");
    assert_eq!(values.format(1, "60", &mut buf), "1900-02-29");
    assert_eq!(values.format(1, "61", &mut buf), "1900-03-01");
    values.epoch1904 = true;
    assert_eq!(values.format(1, "0", &mut buf), "1904-01-01");
    assert_eq!(values.format(1, "NaN", &mut buf), "NaN");
}
