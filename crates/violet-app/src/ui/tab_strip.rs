//! Window the tab controls. File order, pinning and drag targets always use
//! the original tab indices, independent of what fits on this display.
use super::*;

#[derive(Default)]
pub(crate) struct TabStrip {
    first: usize,
    total: usize,
    slots: usize,
    width: Option<f32>,
    selected: Option<usize>,
    wheel: f32,
}

impl TabStrip {
    pub(crate) fn update(&mut self, width: f32, total: usize, selected: Option<usize>) {
        // Two toolbar buttons, paddings and inter-tab gaps. Preserve natural
        // label widths if even the longest allowed names fit.
        let available = (width - 72.).max(1.);
        let mut slots = (available / 150.).floor().max(1.) as usize;
        let paged = total > slots;
        if paged {
            slots = ((available - 56.) / 150.).floor().max(1.) as usize;
        }
        self.width = (total > 0 && available < total as f32 * 217.).then(|| {
            let space = available - if paged { 56. } else { 0. };
            (space / total.min(slots) as f32 - 2.).clamp(80., 215.)
        });
        self.first = self.first.min(total.saturating_sub(slots));
        if self.slots != slots || self.selected != selected || self.total != total {
            if let Some(index) = selected.filter(|&n| n < total) {
                self.first = self.first.min(index).max((index + 1).saturating_sub(slots));
            }
            self.wheel = 0.;
        }
        self.slots = slots;
        self.total = total;
        self.selected = selected;
    }
    fn range(&self) -> Range<usize> {
        self.first..(self.first + self.slots).min(self.total)
    }
    fn shift(&mut self, delta: isize) -> bool {
        let first = self
            .first
            .saturating_add_signed(delta)
            .min(self.total.saturating_sub(self.slots));
        let moved = first != self.first;
        self.first = first;
        moved
    }
    fn scroll(&mut self, delta: f32) -> bool {
        if delta.signum() != self.wheel.signum() {
            self.wheel = 0.;
        }
        self.wheel += delta;
        let steps = (self.wheel / 28.).trunc();
        self.wheel -= steps * 28.;
        self.shift(-(steps as isize))
    }
}

impl Violet {
    pub(super) fn tab_controls_extra(&self) -> f32 {
        if self.docks.frame.center < 730. {
            32.
        } else {
            134.
        }
    }
    fn tab_arrow(&self, forward: bool, cx: &Context<Self>) -> Stateful<Div> {
        let state = &self.navigation.strip;
        let enabled = if forward {
            state.range().end < state.total
        } else {
            state.first > 0
        };
        let (id, sym, label) = if forward {
            ("more-tabs-right", Icon::ChevronRight, "Show later tabs")
        } else {
            ("more-tabs-left", Icon::ChevronLeft, "Show earlier tabs")
        };
        action(id, sym, self.tr(label), self.theme, false)
            .when(!enabled, |d| d.opacity(0.35).cursor_default())
            .on_click(cx.listener(move |v, _, _, cx| {
                if v.navigation.strip.shift(if forward { 1 } else { -1 }) {
                    cx.notify()
                }
            }))
    }

    fn tab(&self, ix: usize, cx: &Context<Self>) -> Stateful<Div> {
        let t = self.theme;
        let bar = &self.navigation.strip;
        let path = &self.tabs[ix];
        let active = !self.panes.is_empty() && self.pane().path == *path;
        let preview = self.preview.as_ref() == Some(path);
        let paused = self.locked_tab(path);
        let pinned = self.navigation.pins.contains(path);
        let menu_path = path.clone();
        let middle = path.clone();
        let label = self.tab_title(path);
        let suffix = self.tab_context(path);
        let duplicate = suffix.is_some();
        let tooltip = if untitled(path) {
            self.tab_title(path)
        } else {
            ws::display_path(path)
        };
        let dirty = self.docs.get(path).is_some_and(FileDoc::unsaved);
        let tooltip = if paused {
            format!(
                "{}\n{tooltip}",
                self.tr("Resume the folder to open its files")
            )
        } else if preview {
            format!(
                "{}\n{tooltip}",
                self.tr("Preview · double-click to keep open")
            )
        } else {
            tooltip
        };
        let close_tip = self.hint("close", "Close tab");
        let p = path.clone();
        let close = p.clone();
        row()
            .id(("tab", ix))
            .rounded(px(5.))
            .h(px(30.))
            .when_some(bar.width, |d, width| d.w(px(width)))
            .when(bar.width.is_none(), |d| d.min_w(px(95.)).max_w(px(215.)))
            .flex_shrink_0()
            .px_2()
            .gap(px(if duplicate || dirty { 5. } else { 8. }))
            .cursor_pointer()
            .when(active, |d| {
                d.bg(rgb(t.paper)).border_1().border_color(rgb(t.line))
            })
            .when(!active, |d| d.hover(move |d| d.bg(rgb(t.hover))))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |v, e: &gpui::MouseDownEvent, _, cx| {
                    v.tab_menu(menu_path.clone(), e.position, cx)
                }),
            )
            .on_mouse_down(
                MouseButton::Middle,
                cx.listener(move |v, _, _, cx| {
                    cx.stop_propagation();
                    v.close(&middle, false);
                    cx.notify()
                }),
            )
            .when(
                self.popup.is_none()
                    && (paused
                        || preview
                        || duplicate
                        || bar.width.is_some()
                        || label.chars().count() >= 22),
                |d| d.tooltip(move |_, cx| cx.new(|_| Tip(tooltip.clone(), t)).into()),
            )
            .child(
                icon(
                    if paused {
                        Icon::Lock
                    } else if pinned {
                        Icon::Pin
                    } else if preview {
                        Icon::Eye
                    } else {
                        file_icon(path)
                    },
                    14.,
                )
                .text_color(rgb(if active { t.link } else { t.faint })),
            )
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .when_some(bar.width, |d, _| d.flex_1())
                    .text_size(px(13.))
                    .text_color(rgb(if active { t.text } else { t.muted }))
                    .child(label),
            )
            .when_some(suffix, |d, parent| {
                d.child(
                    div()
                        .text_size(px(11.))
                        .text_color(rgb(t.faint))
                        .max_w(px(if bar.width.is_some_and(|w| w < 170.) {
                            40.
                        } else {
                            60.
                        }))
                        .flex_shrink_0()
                        .truncate()
                        .child(parent),
                )
            })
            .when(dirty, |s| {
                s.child(
                    div()
                        .id(("unsaved-dot", ix))
                        .rounded_full()
                        .size(px(7.))
                        .flex_shrink_0()
                        .bg(rgb(t.link))
                        .tooltip({
                            let label = self.tr("Unsaved").to_owned();
                            move |_, cx| cx.new(|_| Tip(label.clone(), t)).into()
                        }),
                )
            })
            .child(
                row()
                    .id(("close-tab", ix))
                    .size(px(18.))
                    .flex_shrink_0()
                    .tooltip(move |_, cx| cx.new(|_| Tip(close_tip.clone(), t)).into())
                    .justify_center()
                    .rounded(px(4.))
                    .hover(move |d| d.bg(rgb(t.hover)))
                    .text_color(rgb(t.faint))
                    .child(icon(Icon::X, 12.))
                    .on_click(cx.listener(move |v, _, _, cx| {
                        cx.stop_propagation();
                        v.close(&close, false);
                        cx.notify()
                    })),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |v, _, _, _| v.drag = Some(Drag::Tab(ix))),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(move |v, _, _, cx| {
                    if let Some(Drag::Tab(from)) = v.drag
                        && from != ix
                        && from < v.tabs.len()
                        && ix < v.tabs.len()
                        && v.navigation.pins.contains(&v.tabs[from])
                            == v.navigation.pins.contains(&v.tabs[ix])
                    {
                        let p = v.tabs.remove(from);
                        v.tabs.insert(ix, p);
                        cx.notify();
                    }
                }),
            )
            .on_click(cx.listener(move |v, e: &gpui::ClickEvent, _, cx| {
                if v.popup.is_some() || !v.tabs.contains(&p) {
                    return;
                }
                if e.click_count() > 1 && v.preview.as_ref() == Some(&p) {
                    v.preview = None;
                }
                if let Some(i) = v.panes.iter().position(|pane| pane.path == p) {
                    if v.pane().path != p {
                        v.dismiss();
                        v.active = i;
                        v.view_serial += 1
                    }
                } else {
                    v.switch(p.clone(), None, false, true)
                }
                cx.notify()
            }))
    }
    pub(super) fn tabs(&self, cx: &Context<Self>) -> Div {
        let t = self.theme;
        let bar = &self.navigation.strip;
        let range = bar.range();
        let paged = range.len() < self.tabs.len();
        let mut tabs = row()
            .id("tab-strip")
            .flex_1()
            .h_full()
            .min_w_0()
            .overflow_hidden()
            .when(paged, |d| {
                d.on_scroll(cx.listener(|v, e: &ScrollEvent, _, cx| {
                    let delta = e.delta.pixel_delta(px(28.));
                    let main = if f32::from(delta.x).abs() > f32::from(delta.y).abs() {
                        delta.x
                    } else {
                        delta.y
                    };
                    if v.navigation.strip.scroll(f32::from(main)) {
                        cx.notify()
                    }
                    cx.stop_propagation();
                }))
            })
            .gap(px(2.))
            .px_1();
        for ix in range {
            tabs = tabs.child(self.tab(ix, cx));
        }
        row()
            .h(px(36.))
            .flex_shrink_0()
            .bg(rgb(t.panel))
            .border_b_1()
            .border_color(rgb(t.line))
            .when(paged, |d| d.child(self.tab_arrow(false, cx)))
            .child(tabs)
            .when(paged, |d| d.child(self.tab_arrow(true, cx)))
            .when(!self.panes.is_empty() && !self.current().readonly, |s| {
                let on = self.current().unsaved() || self.current().conflict;
                if self.docks.frame.center >= 730. {
                    s.child(self.text_tool("save", "Save", Icon::Save, on, cx))
                } else {
                    s.child(self.tool("save", Icon::Save, on, cx))
                }
            })
            .child(self.tool("scratch", Icon::Plus, false, cx))
            .child(if self.docks.frame.center >= 730. {
                if self.panes.len() > 1 {
                    self.text_tool("unsplit", "Merge", Icon::PanelLeft, false, cx)
                } else {
                    self.text_tool("split", "Split", Icon::Columns2, false, cx)
                }
            } else if self.panes.len() > 1 {
                self.tool("unsplit", Icon::PanelLeft, true, cx)
            } else {
                self.tool("split", Icon::Columns2, false, cx)
            })
            .pr_1()
    }
}

#[test]
fn bounded_window_follows_keyboard_but_respects_scroll_until_selection_changes() {
    let mut bar = TabStrip::default();
    bar.update(1028., 100, Some(0));
    assert!(bar.range().contains(&0) && bar.range().len() <= 7);
    assert!(bar.scroll(-28.));
    bar.update(1028., 100, Some(0));
    assert_eq!(bar.first, 1);
    bar.update(1028., 100, Some(99));
    assert_eq!(bar.range().end, 100);
    assert!(!bar.shift(1));
    bar.update(312., 100, Some(21));
    assert!(bar.range().contains(&21));
    bar.update(312., 1, Some(0));
    assert_eq!(bar.range(), 0..1);
    bar.update(500., 0, None);
    assert_eq!(bar.range(), 0..0);
}
