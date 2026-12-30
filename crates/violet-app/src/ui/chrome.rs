//! Reuse GPUI's layout, paint and hit-test records around the editor.
//! Normal workspace notifications still invalidate all four views.
use super::*;
use gpui::{Entity, StyleRefinement, WeakEntity};

struct Panel {
    owner: WeakEntity<Violet>,
    slot: Slot,
}
#[derive(Clone, Copy)]
pub(super) enum Slot {
    Title,
    Tabs,
    Side,
    Status,
}

impl Render for Panel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.owner
            .update(cx, |v, cx| match self.slot {
                Slot::Title => v.titlebar(cx),
                Slot::Tabs => v.tabs(cx),
                Slot::Side => v.sidebar(cx),
                Slot::Status => v.status(cx),
            })
            .unwrap_or_else(|_| div())
            .size_full()
    }
}

pub(crate) struct Chrome {
    panels: [Entity<Panel>; 4],
    scroll: Entity<()>,
}

impl Chrome {
    pub(super) fn new(cx: &mut Context<Violet>) -> Box<Self> {
        let owner = cx.weak_entity();
        let panels = [Slot::Title, Slot::Tabs, Slot::Side, Slot::Status].map(|slot| {
            cx.new(|_| Panel {
                owner: owner.clone(),
                slot,
            })
        });
        cx.observe_self(|v, cx| {
            if let Some(cache) = v.chrome.as_ref() {
                for part in &cache.panels {
                    gpui::App::notify(cx, part.entity_id());
                }
            }
        })
        .detach();
        Box::new(Self {
            panels,
            scroll: cx.new(|_| ()),
        })
    }
    pub(super) fn track(&self, cx: &Context<Violet>) {
        self.scroll.read(cx);
    }
    pub(super) fn scrolled(&self, cx: &mut Context<Violet>) {
        self.scroll.update(cx, |_, cx| cx.notify());
    }

    pub(crate) fn editor_changed(&self, outline: bool, cx: &mut Context<Violet>) {
        // The document and status bar track every keystroke. The title,
        // file tree and already-dirty tab strip have no cursor dependency.
        self.scrolled(cx);
        gpui::App::notify(cx, self.panels[Slot::Status as usize].entity_id());
        if outline {
            gpui::App::notify(cx, self.panels[Slot::Side as usize].entity_id());
        }
    }
}

impl Violet {
    pub(super) fn panel(&self, slot: Slot, cx: &Context<Self>) -> AnyElement {
        if let Some(cache) = self.chrome.as_ref() {
            let base = StyleRefinement::default().flex_shrink_0();
            let spec = match slot {
                Slot::Side => base.w(px(self.side_width)).h_full(),
                Slot::Title => base.h(px(38.)).w_full(),
                Slot::Tabs => base.h(px(36.)).w_full(),
                Slot::Status => base.h(px(24.)).w_full(),
            };
            cache.panels[slot as usize]
                .clone()
                .cached(spec)
                .into_any_element()
        } else {
            match slot {
                Slot::Title => self.titlebar(cx),
                Slot::Tabs => self.tabs(cx),
                Slot::Side => self.sidebar(cx),
                Slot::Status => self.status(cx),
            }
            .into_any_element()
        }
    }
}
