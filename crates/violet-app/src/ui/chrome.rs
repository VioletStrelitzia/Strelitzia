//! Reuse GPUI's layout, paint and hit-test records around the editor.
//! The title can stay cached while changing documents in one workspace.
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
    Outline,
}

impl Render for Panel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.owner
            .update(cx, |v, cx| match self.slot {
                Slot::Title => v.titlebar(cx),
                Slot::Tabs => v.tabs(cx),
                Slot::Side => v.sidebar(cx),
                Slot::Status => v.status(cx),
                Slot::Outline => v.outline(cx),
            })
            .unwrap_or_else(|_| div())
            .size_full()
    }
}

pub(crate) struct Chrome {
    panels: [Entity<Panel>; 5],
    scroll: Entity<()>,
}

impl Chrome {
    pub(super) fn new(cx: &mut Context<Violet>) -> Box<Self> {
        let owner = cx.weak_entity();
        let panels = [
            Slot::Title,
            Slot::Tabs,
            Slot::Side,
            Slot::Status,
            Slot::Outline,
        ]
        .map(|slot| {
            cx.new(|_| Panel {
                owner: owner.clone(),
                slot,
            })
        });
        let mut title = None;
        cx.observe_self(move |v, cx| {
            if let Some(cache) = v.chrome.as_ref() {
                let next = (
                    v.theme,
                    v.chinese(),
                    v.docks.outline,
                    v.docks.frame.width,
                    v.panes
                        .get(v.active)
                        .map(|p| (p.back.is_empty(), p.forward.is_empty())),
                );
                let changed = title != Some(next);
                title = Some(next);
                for part in &cache.panels[usize::from(!changed)..] {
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
    pub(crate) fn scrolled(&self, cx: &mut Context<Violet>) {
        self.scroll.update(cx, |_, cx| cx.notify());
    }

    /// Directory membership affects the file list, not the status or tabs.
    pub(crate) fn folder_changed(&self, cx: &mut Context<Violet>) {
        gpui::App::notify(cx, self.panels[Slot::Side as usize].entity_id());
    }

    pub(crate) fn editor_changed(&self, outline: bool, cx: &mut Context<Violet>) {
        // The document and status bar track every keystroke. The title,
        // file tree and already-dirty tab strip have no cursor dependency.
        self.scrolled(cx);
        gpui::App::notify(cx, self.panels[Slot::Status as usize].entity_id());
        if outline {
            gpui::App::notify(cx, self.panels[Slot::Outline as usize].entity_id());
        }
    }
}

impl Violet {
    pub(super) fn panel(&self, slot: Slot, cx: &Context<Self>) -> AnyElement {
        if let Some(cache) = self.chrome.as_ref() {
            let base = StyleRefinement::default().flex_shrink_0();
            let spec = match slot {
                Slot::Side => base.w(px(self.docks.frame.left)).h_full(),
                Slot::Outline => base.w(px(workbench::OUTLINE)).h_full(),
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
                Slot::Outline => self.outline(cx),
            }
            .into_any_element()
        }
    }
}
