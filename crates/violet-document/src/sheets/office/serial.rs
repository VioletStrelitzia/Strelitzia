//! Excel presentation only. Values are day serials in a workbook's epoch.
//! No time zones, duration arithmetic or intermediate date/time strings.
const BASE: u32 = 693_593; // 1899-12-30, counting 0001-01-01 as zero.
const LAST: u32 = 3_652_058; // 9999-12-31
const MONTHS: [[u16; 12]; 2] = [
    [0, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334],
    [0, 31, 60, 91, 121, 152, 182, 213, 244, 274, 305, 335],
];

fn date(days: u32, epoch1904: bool) -> Option<(u32, u32, u32)> {
    let offset = if epoch1904 {
        1462
    } else if days == 60 {
        // Excel preserves this fictional date for compatibility.
        return Some((1900, 2, 29));
    } else {
        u32::from(days < 60)
    };
    if days > LAST - BASE - offset {
        return None;
    }
    let d = days + BASE + offset;
    // Four centuries end in one leap day. Keep it inside the last
    // century and last year instead of carrying into the next cycle.
    let cycle = d / 146097;
    let d = d % 146097;
    let century = (d / 36524).min(3);
    let d = d - century * 36524;
    let quad = d / 1461;
    let d = d % 1461;
    let year = (d / 365).min(3);
    let day = (d - year * 365) as u16;
    let year = 1 + 400 * cycle + 100 * century + 4 * quad + year;
    let leap = year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400));
    let starts = &MONTHS[usize::from(leap)];
    let month = starts.partition_point(|&n| n <= day);
    Some((year, month as u32, u32::from(day - starts[month - 1]) + 1))
}

fn two(dst: &mut [u8], n: u32) {
    dst[0] = b'0' + (n / 10) as u8;
    dst[1] = b'0' + (n % 10) as u8;
}

pub(super) fn display<'a>(
    raw: &'a str,
    epoch1904: bool,
    show_date: bool,
    show_time: bool,
    buf: &'a mut [u8; 19],
) -> &'a str {
    let Some(n) = raw
        .parse::<f64>()
        .ok()
        .filter(|n| (0.0..2_958_466.0).contains(n))
    else {
        return raw;
    };
    let mut len = 0;
    if show_date {
        let Some((year, month, day)) = date(n as u32, epoch1904) else {
            return raw;
        };
        two(&mut buf[..2], year / 100);
        two(&mut buf[2..4], year % 100);
        buf[4] = b'-';
        two(&mut buf[5..7], month);
        buf[7] = b'-';
        two(&mut buf[8..10], day);
        len = 10;
    }
    if show_time {
        if show_date {
            buf[len] = b' ';
            len += 1;
        }
        let seconds = (n.fract() * 86400.).round() as u32 % 86400;
        let t = &mut buf[len..];
        two(t, seconds / 3600);
        t[2] = b':';
        two(&mut t[3..5], seconds / 60 % 60);
        t[5] = b':';
        two(&mut t[6..], seconds % 60);
        len += 8;
    }
    std::str::from_utf8(&buf[..len]).unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn excel_edges_and_unsupported_numbers() {
        for (value, mac, expected) in [
            ("0", false, "1899-12-31"),
            ("1", false, "1900-01-01"),
            ("59", false, "1900-02-28"),
            ("60", false, "1900-02-29"),
            ("61", false, "1900-03-01"),
            ("1462", false, "1904-01-01"),
            ("0", true, "1904-01-01"),
            ("59", true, "1904-02-29"),
            ("60", true, "1904-03-01"),
            ("36585", false, "2000-02-29"),
            ("2958465", false, "9999-12-31"),
            ("2957003", true, "9999-12-31"),
            ("2957004", true, "2957004"),
            ("2958466", false, "2958466"),
            ("-1", false, "-1"),
            ("NaN", false, "NaN"),
            ("1e100", false, "1e100"),
            ("bad", false, "bad"),
        ] {
            assert_eq!(display(value, mac, true, false, &mut [0; 19]), expected);
        }
        let mut buf = [0; 19];
        assert_eq!(
            display("60.5", false, true, true, &mut buf),
            "1900-02-29 12:00:00"
        );
        assert_eq!(display("0.25", true, false, true, &mut buf), "06:00:00");
        assert_eq!(
            display("0.99999999", false, false, true, &mut buf),
            "00:00:00"
        );
    }

    #[test]
    #[ignore = "Explicit oracle check against Jiff over the full Excel date range"]
    fn exhaust_calendar_against_previous_date_arithmetic() {
        let base = jiff::civil::date(1899, 12, 30);
        for n in 0..=2_958_465 {
            for mac in [false, true] {
                let day = if mac { n + 1462 } else { n + u32::from(n < 60) };
                let expected = if !mac && n == 60 {
                    Some((1900, 2, 29))
                } else {
                    base.checked_add(jiff::Span::new().days(day as i32))
                        .ok()
                        .map(|d| (d.year() as u32, d.month() as u32, d.day() as u32))
                };
                assert_eq!(date(n, mac), expected, "{n} / 1904={mac}");
            }
        }
    }
}
