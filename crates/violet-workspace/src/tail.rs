//! A bounded log snapshot. Byte offsets refer to the file, not the decoded display.
use anyhow::{Result, ensure};
use std::{
    borrow::Cow,
    fs::File,
    io::{Read, Seek, SeekFrom},
    ops::Range,
    path::Path,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use violet_core::{Rope, boundary};

const WINDOW: u64 = 64 << 10;
const OVERLAP: usize = 64;
const RECHECK: Duration = Duration::from_secs(30);

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Stamp {
    identity: Option<(u64, u64)>,
    modified: Option<SystemTime>,
}

impl Stamp {
    pub(crate) fn remote(mtime: Option<u32>) -> Self {
        Self {
            identity: None,
            modified: mtime.map(|s| UNIX_EPOCH + Duration::from_secs(s.into())),
        }
    }
}

#[derive(Clone)]
pub struct Tail {
    pub text: Rope,
    pub len: u64,
    stamp: Stamp,
    verified: Instant,
    lossless: bool,
}

impl Tail {
    pub(crate) fn local(path: &Path, old: Option<&Self>) -> Result<Option<Self>> {
        let mut file = File::open(path)?;
        let m = file.metadata()?;
        ensure!(m.is_file(), "Expected regular file");
        let stamp = Stamp {
            identity: Some(crate::platform::info(&file, &m)?.id),
            modified: m.modified().ok(),
        };
        Self::poll(old, m.len(), stamp, |r, bytes| {
            file.seek(SeekFrom::Start(r.start))?;
            Ok(file.read_exact(bytes)?)
        })
    }

    pub(crate) fn poll(
        old: Option<&Self>,
        len: u64,
        stamp: Stamp,
        mut read: impl FnMut(Range<u64>, &mut [u8]) -> Result<()>,
    ) -> Result<Option<Self>> {
        let start = len.saturating_sub(WINDOW);
        // SFTP v3 timestamps can be coarse or missing. Periodically revalidate the
        // entire window even for an apparently unchanged or append-only file.
        if let Some(prev) =
            old.filter(|p| p.verified.elapsed() < RECHECK && p.stamp.identity == stamp.identity)
        {
            if prev.len == len && prev.stamp == stamp && stamp.modified.is_some() {
                return Ok(None);
            }
            if prev.len > 0
                && len > prev.len
                && prev.lossless
                && len - prev.len < WINDOW - OVERLAP as u64 - 4
            {
                let n = prev.text.len_bytes();
                let at = boundary(&prev.text, n.saturating_sub(OVERLAP));
                let overlap = n - at;
                let from = prev.len - overlap as u64;
                let mut bytes = vec![0; (len - from) as usize];
                read(from..len, &mut bytes)?;
                let (check, delta) = bytes.split_at(overlap);
                if prev.text.byte_slice(at..).bytes().eq(check.iter().copied())
                    && let Ok(add) = std::str::from_utf8(delta)
                {
                    let mut text = prev.text.clone();
                    let trim = start.saturating_sub(prev.len - n as u64) as usize;
                    if trim > 0 {
                        let chars = text.byte_to_char(trim);
                        text.remove(..chars + usize::from(text.char_to_byte(chars) < trim));
                    }
                    text.insert(text.len_chars(), add);
                    return Ok(Some(Self {
                        text,
                        len,
                        stamp,
                        verified: prev.verified,
                        lossless: true,
                    }));
                }
            }
        }
        let mut data = vec![0; (len - start) as usize];
        if !data.is_empty() {
            read(start..len, &mut data)?;
        }
        let skip = if start == 0 {
            0
        } else {
            data.iter()
                .take(3)
                .take_while(|b| **b & 0xc0 == 0x80)
                .count()
        };
        let raw = crate::storage::decode_text(&data[skip..]);
        let body = if start == 0 {
            raw.strip_prefix('\u{feff}').unwrap_or(&raw)
        } else {
            &raw
        };
        Ok(Some(Self {
            text: Rope::from_str(body),
            len,
            stamp,
            verified: Instant::now(),
            lossless: matches!(raw, Cow::Borrowed(_)),
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn append_matches_full_tail_and_rechecks_coarse_timestamps() -> Result<()> {
        let mut data = "中文𠀀\r\n".repeat(8000).into_bytes();
        let mut bytes = 0;
        let mut poll = |old: Option<&Tail>, data: &[u8], time| {
            Tail::poll(
                old,
                data.len() as u64,
                Stamp::remote(Some(time)),
                |r, dest| {
                    bytes += dest.len();
                    dest.copy_from_slice(&data[r.start as usize..r.end as usize]);
                    Ok(())
                },
            )
        };
        let mut tail = poll(None, &data, 1)?.unwrap();
        assert!(poll(Some(&tail), &data, 1)?.is_none());
        for add in [b"x".as_slice(), "甲".as_bytes(), b"\r", b"\n"] {
            data.extend_from_slice(add);
            tail = poll(Some(&tail), &data, 1)?.unwrap();
            assert_eq!(tail.text, poll(None, &data, 1)?.unwrap().text);
        }
        data[90000] = b'Z';
        assert!(poll(Some(&tail), &data, 1)?.is_none());
        tail.verified -= RECHECK;
        let refreshed = poll(Some(&tail), &data, 1)?.unwrap();
        assert_ne!(refreshed.text, tail.text);
        assert!(bytes <= 6 * WINDOW as usize + 4 * (OVERLAP + 3) + 6);
        Ok(())
    }

    #[test]
    fn local_log_survives_partial_characters_truncation_and_replacement() -> Result<()> {
        use std::{fs, io::Write};
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("service.log");
        let mut writer = File::create(&path)?;
        let mut tail = Tail::local(&path, None)?.unwrap();
        for chunk in ["\u{feff}start".as_bytes(), b"\xe4\xb8", b"\xad"] {
            writer.write_all(chunk)?;
            tail = Tail::local(&path, Some(&tail))?.unwrap();
            assert_eq!(tail.text, Tail::local(&path, None)?.unwrap().text);
        }
        assert_eq!(tail.text, "start中");
        fs::write(&path, "abc")?;
        tail = Tail::local(&path, Some(&tail))?.unwrap();
        assert_eq!(tail.text, "abc");
        fs::rename(&path, dir.path().join("rotated"))?;
        fs::write(&path, "xyz")?;
        assert_eq!(Tail::local(&path, Some(&tail))?.unwrap().text, "xyz");
        Ok(())
    }
}
