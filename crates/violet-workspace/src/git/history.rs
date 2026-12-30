//! A frontier holds only parents not yet visited in topological order.
use super::{Command, Path, Result, ensure, git_output};

const PAGE: usize = 100;
const MAX_LANES: usize = 128;

#[derive(Clone, Default)]
pub struct HistoryCursor {
    pub page: usize,
    expected: String,
    lanes: Vec<Option<String>>,
}

#[derive(Default)]
pub struct HistoryPage {
    pub width: usize,
    pub rows: Vec<Commit>,
    pub next: Option<HistoryCursor>,
}

pub struct Commit {
    pub id: String,
    pub refs: String,
    pub subject: String,
    pub lane: usize,
    pub incoming: bool,
    pub through: u128,
    pub parents: Vec<usize>,
}

fn object_id(id: &str) -> Result<&str> {
    ensure!(
        matches!(id.len(), 40 | 64) && id.bytes().all(|c| c.is_ascii_hexdigit()),
        "Invalid Git object ID"
    );
    Ok(id)
}

impl HistoryCursor {
    fn lane(&mut self, id: &str) -> Result<usize> {
        if let Some(i) = self.lanes.iter().position(|s| s.as_deref() == Some(id)) {
            return Ok(i);
        }
        let i = self
            .lanes
            .iter()
            .position(Option::is_none)
            .unwrap_or(self.lanes.len());
        ensure!(i < MAX_LANES, "Git graph exceeds 128 concurrent branches");
        if i == self.lanes.len() {
            self.lanes.push(None);
        }
        self.lanes[i] = Some(id.to_owned());
        Ok(i)
    }

    fn parse(mut self, bytes: &[u8]) -> Result<HistoryPage> {
        let text = String::from_utf8_lossy(bytes);
        let fields: Vec<_> = text
            .split_terminator('\0')
            .take(4 * (PAGE + 1) + 1)
            .collect();
        ensure!(
            fields.len() % 4 == 0 && fields.len() <= 4 * (PAGE + 1),
            "Invalid Git log"
        );
        ensure!(
            self.expected.is_empty() || fields.first() == Some(&self.expected.as_str()),
            "History changed. Reopen the repository."
        );
        let mut result = HistoryPage::default();
        for record in fields.as_chunks::<4>().0 {
            let id = object_id(record[0])?;
            if result.rows.len() == PAGE {
                self.page += 1;
                self.expected = id.to_owned();
                result.next = Some(self);
                break;
            }
            let incoming = self.lanes.iter().any(|l| l.as_deref() == Some(id));
            let lane = self.lane(id)?;
            self.lanes[lane] = None;
            let through = self
                .lanes
                .iter()
                .enumerate()
                .fold(0u128, |bits, (i, l)| bits | ((l.is_some() as u128) << i));
            let mut parents = Vec::new();
            for parent in record[1].split_ascii_whitespace() {
                ensure!(parents.len() < MAX_LANES, "Too many merge parents");
                let parent = object_id(parent)?;
                // Continue the first parent in this lane unless it already has a lane.
                if parents.is_empty() && !self.lanes.iter().any(|l| l.as_deref() == Some(parent)) {
                    self.lanes[lane] = Some(parent.into());
                }
                parents.push(self.lane(parent)?);
            }
            result.width = self.lanes.len();
            result.rows.push(Commit {
                id: id.to_owned(),
                refs: record[2].chars().take(512).collect(),
                subject: record[3].chars().take(512).collect(),
                lane,
                incoming,
                through,
                parents,
            });
        }
        if let Some(cursor) = &mut result.next {
            while cursor.lanes.last().is_some_and(Option::is_none) {
                cursor.lanes.pop();
            }
        }
        Ok(result)
    }
}

pub fn history(root: &Path, command: Command, cursor: HistoryCursor) -> Result<HistoryPage> {
    let options = format!(
        "log --all --decorate=short --no-color --no-show-signature --topo-order --skip={} --max-count={} -z --format=%H%x00%P%x00%D%x00%s",
        cursor.page * PAGE,
        PAGE + 1
    );
    cursor.parse(&git_output(root, command, &options)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn merge_across_page_boundary() -> Result<()> {
        let mut log = String::new();
        for i in 0..PAGE - 1 {
            log.push_str(&format!("{i:040x}\0{:040x}\0\0step\0", i + 1));
        }
        log.push_str(&format!(
            "{:040x}\0{:040x} {:040x}\0main\0merge\0",
            PAGE - 1,
            PAGE + 1,
            PAGE
        ));
        let child = format!("{PAGE:040x}\0{:040x}\0topic\0feature\0", PAGE + 2);
        log.push_str(&child);
        let page = HistoryCursor::default().parse(log.as_bytes())?;
        assert_eq!(page.rows.last().unwrap().parents, [0, 1]);
        let cursor = page.next.unwrap();
        assert!(cursor.clone().parse(log.as_bytes()).is_err());
        let next = format!(
            "{child}{:040x}\0{:040x}\0\0other\0{:040x}\0\0\0base\0",
            PAGE + 1,
            PAGE + 2,
            PAGE + 2
        );
        let page = cursor.parse(next.as_bytes())?;
        assert_eq!((page.rows[0].lane, page.rows[0].through), (1, 1));
        assert_eq!(page.rows[1].parents, [1]);
        assert!(page.rows[2].parents.is_empty());
        Ok(())
    }
}
