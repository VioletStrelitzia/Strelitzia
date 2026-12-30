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
    pub(super) fn format<'a>(&self, i: usize, raw: &'a str) -> Cow<'a, str> {
        let style = self.types.get(i).copied().unwrap_or_default();
        if matches!(style, Style::Raw) {
            return Cow::Borrowed(raw);
        }
        let Some(n) = raw
            .parse::<f64>()
            .ok()
            .filter(|n| (0.0..2_958_466.0).contains(n))
        else {
            return Cow::Borrowed(raw);
        };
        let seconds = ((n.fract() * 86400.).round() as u32) % 86400;
        let time = || {
            format!(
                "{:02}:{:02}:{:02}",
                seconds / 3600,
                seconds / 60 % 60,
                seconds % 60
            )
        };
        if matches!(style, Style::Time) {
            return time().into();
        }
        let days = n.floor() as i32;
        let date = if !self.epoch1904 && days == 60 {
            "1900-02-29".into()
        } else {
            let serial = if self.epoch1904 {
                days + 1462
            } else {
                days + i32::from(days < 60)
            };
            let Ok(date) =
                jiff::civil::date(1899, 12, 30).checked_add(jiff::Span::new().days(serial))
            else {
                return Cow::Borrowed(raw);
            };
            date.to_string()
        };
        if matches!(style, Style::DateTime) {
            format!("{} {}", date, time()).into()
        } else {
            date.into()
        }
    }
}

#[test]
fn excel_date_epochs_and_fractional_days() {
    let mut values = Styles {
        types: vec![Style::DateTime, Style::Date],
        epoch1904: false,
    };
    assert_eq!(values.format(0, "1.5"), "1900-01-01 12:00:00");
    assert_eq!(values.format(1, "60"), "1900-02-29");
    assert_eq!(values.format(1, "61"), "1900-03-01");
    values.epoch1904 = true;
    assert_eq!(values.format(1, "0"), "1904-01-01");
    assert_eq!(values.format(1, "NaN"), "NaN");
}
