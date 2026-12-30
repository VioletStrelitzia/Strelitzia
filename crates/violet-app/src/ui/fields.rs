//! Use the exact line and horizontal scroll offset used for painting each
//! single-line input. The authentication prompt owns a separate secure input.
use super::*;
use std::{cell::RefCell, rc::Rc};

struct Painted {
    origin: Pixels,
    line: gpui::ShapedLine,
}
#[derive(Default, Clone)]
pub(crate) struct FieldMap(Rc<RefCell<[Option<Box<Painted>>; 4]>>);

impl FieldMap {
    pub(crate) fn hit(&self, ix: usize, x: Pixels) -> Option<usize> {
        let map = self.0.borrow();
        let painted = map.get(ix)?.as_ref()?;
        let off = x - painted.origin;
        let line = &painted.line;
        let i = line.closest_index_for_x(off);
        // GPUI's final glyph has no following origin to bisect.
        if i == line.len
            && line.len > 0
            && off < line.width
            && let Some(at) = line.index_for_x(off)
            && off < (line.x_for_index(at) + line.width) / 2.
        {
            return Some(at);
        }
        Some(i)
    }
}

impl Violet {
    /// Occluding panels hide the window hitbox, including its drag listeners.
    /// Only forward drags begun by an input in the panel. Never let a form
    /// continue selection or resize operations in the document behind it.
    pub(super) fn input_surface(&self, panel: Div, cx: &Context<Self>) -> Div {
        panel
            .occlude()
            .on_mouse_move(cx.listener(|v, e, w, cx| {
                if matches!(
                    v.drag,
                    Some(Drag::Field(_) | Drag::Message | Drag::MessageScroll(_))
                ) {
                    v.mouse_move(e, w, cx)
                }
            }))
            .on_mouse_up(MouseButton::Left, cx.listener(|v, _, _, cx| v.end_drag(cx)))
    }

    pub(super) fn palette_field(&self, p: &Palette, ix: usize, cx: &Context<Self>) -> AnyElement {
        let active = ix == p.field && self.dialog.is_none() && self.popup.is_none();
        let (s, sel) = if active && let Some(m) = &self.ime {
            (m.rope.to_string(), m.selection)
        } else {
            (p.fields[ix].text().to_string(), p.sel[ix])
        };
        self.field_line(s, sel, active, p.field_map.clone(), ix, cx)
    }

    pub(super) fn review_label(&self, value: &str, ix: usize, cx: &Context<Self>) -> AnyElement {
        self.field_line(
            value.to_owned(),
            Selection::at(0),
            false,
            FieldMap::default(),
            ix,
            cx,
        )
    }

    fn field_line(
        &self,
        s: String,
        sel: Selection,
        active: bool,
        map: FieldMap,
        ix: usize,
        cx: &Context<Self>,
    ) -> AnyElement {
        let t = self.theme;
        let focus = self.focus.clone();
        let entity = cx.entity();
        let fonts = self.fonts.clone();
        let pointer = map.clone();
        let painted = canvas(
            |_, _, _| (),
            move |bounds, _, w, cx| {
                let mut run = fonts.run(s.len(), Ink::Normal, true, false, t);
                run.font = fonts.mono.clone();
                let layout =
                    w.text_system()
                        .shape_line(SharedString::from(s), px(15.), &[run], None);
                let x = layout.x_for_index(sel.head);
                let origin =
                    bounds.origin - point((x - bounds.size.width + px(8.)).max(px(0.)), px(0.));
                if active {
                    let caret = Bounds::new(origin + point(x, px(4.)), size(px(1.5), px(22.)));
                    w.handle_input(&focus, ElementInputHandler::new(caret, entity), cx);
                }
                w.with_content_mask(Some(ContentMask { bounds }), |w| {
                    if active {
                        let r = sel.range();
                        let a = layout.x_for_index(r.start);
                        let b = layout.x_for_index(r.end);
                        let rect = Bounds::new(
                            origin + point(a, px(4.)),
                            size((b - a).max(px(1.5)), px(22.)),
                        );
                        w.paint_quad(fill(
                            rect,
                            rgb(if r.is_empty() { t.accent } else { t.selected }),
                        ));
                    }
                    let _ = layout.paint(origin, px(30.), TextAlign::Left, None, w, cx);
                });
                map.0.borrow_mut()[ix] = Some(Box::new(Painted {
                    origin: origin.x,
                    line: layout,
                }));
            },
        )
        .size_full();
        div()
            .id(("field-text", ix))
            .size_full()
            .cursor_text()
            .child(painted)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |v, ev: &gpui::MouseDownEvent, w, cx| {
                    if v.dialog.is_some() || v.ime.is_some() || v.remote.attempt.is_some() {
                        return;
                    }
                    let Some(at) = pointer.hit(ix, ev.position.x) else {
                        return;
                    };
                    if v.palette.is_none() {
                        v.focus_review(ix, cx);
                    }
                    let Some(p) = v.palette.as_mut() else { return };
                    let t = p.fields[ix].text();
                    let at = boundary(t, at);
                    p.field = ix;
                    p.sel[ix] = if ev.click_count >= 3 {
                        Selection {
                            anchor: 0,
                            head: t.len_bytes(),
                        }
                    } else if ev.click_count == 2 {
                        input::word(t, at)
                    } else if ev.modifiers.shift {
                        Selection {
                            anchor: p.sel[ix].anchor,
                            head: at,
                        }
                    } else {
                        Selection::at(at)
                    };
                    if ev.click_count == 1 {
                        v.drag = Some(Drag::Field(ix));
                    }
                    v.focus.focus(w, cx);
                    w.notify_text_input_changed(&v.focus);
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
            .into_any_element()
    }
}
