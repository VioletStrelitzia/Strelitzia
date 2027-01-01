//! Versioned state shared by the full pass, local updater and background workers.
use super::*;
use violet_markdown::{
    BlockIndex, BlockKind as K, Builder, Checkpoint, Dependencies as D, ParseStats,
};

#[derive(Clone)]
pub(super) struct State {
    pub text: Rope,
    pub blocks: BlockIndex,
    pub stats: ParseStats,
    pub samples: u64,
    #[cfg(feature = "md-native")]
    pub windows: Option<Arc<windowed::Windows>>,
    #[cfg(feature = "md-native")]
    pub defs: Option<Arc<violet_markdown_native::Definitions>>,
}
impl State {
    pub fn new(text: &Rope) -> Self {
        Self {
            text: text.clone(),
            blocks: Default::default(),
            stats: ParseStats::default(),
            samples: 0,
            #[cfg(feature = "md-native")]
            windows: None,
            #[cfg(feature = "md-native")]
            defs: None,
        }
    }
}
#[derive(Default)]
pub(super) struct Indexer {
    blocks: Builder,
    pub(super) cursor: source_lines::SourceLines,
}
impl Indexer {
    #[inline]
    pub fn see(&mut self, t: &Rope, s: &Input<'_>, ev: &Event<'_>, r: &Range<usize>, top: bool) {
        if top && r.start < s.len() {
            let kind = match ev {
                Event::Start(Tag::Paragraph) => K::Paragraph,
                Event::Start(Tag::Heading { .. }) => K::Heading,
                Event::Start(Tag::List(_)) => K::List,
                Event::Start(Tag::BlockQuote) => K::Quote,
                Event::Start(Tag::CodeBlock(_)) => K::Fence,
                Event::Start(Tag::Table(_)) => K::Table,
                Event::Start(Tag::HtmlBlock) => K::Html,
                Event::Start(Tag::FootnoteDefinition(_)) => K::Definition,
                Event::Rule => K::Rule,
                Event::DisplayMath(_) => K::Math,
                _ => return,
            };
            let (line, base, _) = self.cursor.at(t, s, r.start);
            self.blocks.start(base, line, kind, Checkpoint::default());
        }
        match ev {
            Event::Start(Tag::Link { link_type, .. } | Tag::Image { link_type, .. }) => {
                use violet_markdown::LinkType::*;
                self.blocks
                    .depend(if matches!(link_type, Reference | Collapsed | Shortcut) {
                        D::REFERENCE
                    } else {
                        D::LINK
                    });
            }
            Event::Start(Tag::FootnoteDefinition(_)) | Event::FootnoteReference(_) => {
                self.blocks.depend(D::FOOTNOTE)
            }
            _ => {}
        }
    }
    pub fn finish(self, text: &Rope) -> BlockIndex {
        self.blocks.finish(text.len_bytes(), text.len_lines())
    }
}
impl Document {
    pub(super) fn region_cost(&self) -> usize {
        #[cfg(feature = "md-native")]
        if let Some(views) = self.md.as_ref().and_then(|m| m.windows.as_ref()) {
            return views.extra_bytes();
        }
        #[cfg(feature = "md-native")]
        if let Some(defs) = self.md.as_ref().and_then(|m| m.defs.as_deref()) {
            return defs.storage_bytes();
        }
        0
    }
    pub fn reclaimable(&self, source_bytes: usize) -> usize {
        self.cache_weight(source_bytes)
            .saturating_sub(if self.md.is_some() { source_bytes } else { 0 })
    }
    pub fn trusted_line(&self, n: usize) -> bool {
        if let Some(limit) = self.trusted_until {
            return n < limit;
        }
        #[cfg(feature = "md-native")]
        if self.md.as_ref().is_some_and(|s| s.windows.is_some()) {
            return self.projected_region(n);
        }
        true
    }
    pub fn blocks(&self) -> Option<&BlockIndex> {
        self.md.as_ref().map(|m| &m.blocks)
    }
    pub fn parse_stats(&self) -> ParseStats {
        self.md.as_ref().map_or_else(Default::default, |m| m.stats)
    }
    pub fn table_sample_version(&self) -> u64 {
        self.md.as_ref().map_or(0, |m| m.samples)
    }
    pub(super) fn share_markdown(&self) -> Self {
        Self {
            rows: self.rows.clone(),
            md: self.md.clone(),
            trusted_until: self.trusted_until,
            outline: self.outline.clone(),
            folds: self.folds.clone(),
            fences: self.fences.clone(),
            deferred: self.deferred.clone(),
            diagrams: self.diagrams.clone(),
            ..Default::default()
        }
    }
}
