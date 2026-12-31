//! Pure byte accounting. A protected buffer is never an eviction candidate.
use super::DocumentId;

#[derive(Clone, Copy, Debug)]
pub struct Resource {
    pub owner: DocumentId,
    pub bytes: usize,
    pub rebuild_us: u64,
    pub last_used: u64,
    pub visits: u32,
    pub visible: bool,
    pub disposable: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct ResourceBudget {
    pub limit: usize,
    pub used: usize,
}
impl ResourceBudget {
    pub fn remaining(self) -> usize {
        self.limit.saturating_sub(self.used)
    }
    pub fn over(self) -> bool {
        self.used > self.limit
    }
    pub fn record(&mut self, bytes: usize) {
        self.used = self.used.saturating_add(bytes)
    }
    pub fn release(&mut self, bytes: usize) {
        self.used = self.used.saturating_sub(bytes)
    }
    /// Evict by age until a cost-aware policy proves better with real workloads.
    pub fn victims(self, resources: &mut [Resource]) -> impl Iterator<Item = DocumentId> + '_ {
        let mut excess = self.used.saturating_sub(self.limit);
        resources.sort_unstable_by_key(|item| (item.last_used, item.owner.0));
        resources
            .iter()
            .filter(|r| r.disposable && !r.visible && r.bytes != 0)
            .map_while(move |r| {
                if excess == 0 {
                    None
                } else {
                    excess = excess.saturating_sub(r.bytes);
                    Some(r.owner)
                }
            })
    }
}

#[test]
fn old_dirty_or_visible_text_is_never_a_victim() {
    let base = Resource {
        owner: DocumentId(0),
        bytes: 80,
        last_used: 1,
        visits: 1,
        rebuild_us: 0,
        visible: false,
        disposable: true,
    };
    let mut items = [
        Resource {
            visible: true,
            ..base
        },
        Resource {
            disposable: false,
            ..base
        },
        Resource {
            owner: DocumentId(7),
            last_used: 7,
            ..base
        },
        Resource {
            owner: DocumentId(2),
            last_used: 2,
            ..base
        },
    ];
    let budget = ResourceBudget {
        limit: 260,
        used: 320,
    };
    assert_eq!(
        budget.victims(&mut items).collect::<Vec<_>>(),
        [DocumentId(2)]
    );
}
