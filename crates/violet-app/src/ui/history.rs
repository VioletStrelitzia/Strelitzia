use super::*;
use gpui::{ListHorizontalSizingBehavior, PathBuilder};

impl Violet {
    pub(super) fn commit_history(&self, cx: &Context<Self>) -> Div {
        let Some(state) = &self.history else {
            return div();
        };
        let t = self.theme;
        let mut header = row()
            .h(px(34.))
            .gap_1()
            .flex_shrink_0()
            .child(
                action(
                    "history-back",
                    Icon::ArrowLeft,
                    self.tr("Git status"),
                    t,
                    false,
                )
                .on_click(cx.listener(|v, _, w, cx| v.command("git", w, cx))),
            )
            .child(space().truncate().child(self.root_label(&state.root)))
            .child((state.page + 1).to_string());
        for (label, icon, page) in [
            if state.page > 0 && state.cursors.len() == 1 {
                ("First page", Icon::ChevronsLeft, Some(0))
            } else {
                ("Previous", Icon::ChevronLeft, state.page.checked_sub(1))
            },
            (
                "Next",
                Icon::ChevronRight,
                state.data.next.as_ref().map(|c| c.page),
            ),
        ] {
            if let Some(page) = page {
                let root = state.root.clone();
                header = header.child(action(label, icon, self.tr(label), t, false).on_click(
                    cx.listener(move |v, _, _, cx| {
                        v.show_history(root.clone(), page);
                        cx.notify()
                    }),
                ));
            }
        }
        let panel = div().flex().flex_col().size_full().child(header);
        if state.data.rows.is_empty() {
            return panel.child(div().px_2().text_color(rgb(t.faint)).child(self.tr(
                if state.loading {
                    "Loading…"
                } else {
                    "No commits"
                },
            )));
        }
        let graph_width = 18. + 13. * state.data.width.saturating_sub(1) as f32;
        let item_width = (self.docks.frame.left - 12.).max(graph_width + 120.);
        panel.child(
            uniform_list(
                ("history", state.request as usize),
                state.data.rows.len(),
                cx.processor(move |v, range: Range<usize>, _, cx| {
                    let Some(state) = &v.history else {
                        return vec![];
                    };
                    range
                        .filter_map(|i| {
                            let commit = state.data.rows.get(i)?;
                            let t = v.theme;
                            let detail = format!("{}  {}", &commit.id[..8], commit.refs);
                            let id = commit.id.to_string();
                            let tip = format!(
                                "{}\n{}\n{}",
                                detail,
                                commit.subject,
                                v.tr("View active file at this revision")
                            );
                            let lane = commit.lane;
                            let incoming = commit.incoming;
                            let through = commit.through;
                            let parents = commit.parents.clone();
                            let graph = canvas(
                                |_, _, _| (),
                                move |bounds, _, w, _| {
                                    paint_graph(bounds, w, t, lane, incoming, through, &parents);
                                },
                            )
                            .w(px(graph_width))
                            .h_full()
                            .flex_shrink_0();
                            Some(
                                row()
                                    .id(("commit", i))
                                    .cursor_pointer()
                                    .on_click(cx.listener(move |v, _, _, cx| {
                                        v.inspect_file(ws::GitView::Revision(id.clone()));
                                        cx.notify()
                                    }))
                                    .h(px(44.))
                                    .w(px(item_width))
                                    .gap_1()
                                    .px_1()
                                    .overflow_hidden()
                                    .hover(move |d| d.bg(rgb(t.hover)))
                                    .child(graph)
                                    .child(
                                        space()
                                            .flex()
                                            .flex_col()
                                            .justify_center()
                                            .child(
                                                div()
                                                    .text_size(px(13.))
                                                    .line_height(px(18.))
                                                    .text_color(rgb(t.text))
                                                    .truncate()
                                                    .child(commit.subject.clone()),
                                            )
                                            .child(
                                                div()
                                                    .text_size(px(11.))
                                                    .line_height(px(16.))
                                                    .truncate()
                                                    .text_color(rgb(if commit.refs.is_empty() {
                                                        t.faint
                                                    } else {
                                                        t.link
                                                    }))
                                                    .child(detail),
                                            ),
                                    )
                                    .tooltip(move |_, cx| cx.new(|_| Tip(tip.clone(), t)).into()),
                            )
                        })
                        .collect()
                }),
            )
            .with_horizontal_sizing_behavior(ListHorizontalSizingBehavior::Unconstrained)
            .w_full()
            .min_w_0()
            .flex_1(),
        )
    }
}

fn paint_graph(
    bounds: Bounds<Pixels>,
    w: &mut Window,
    t: Theme,
    lane: usize,
    incoming: bool,
    mut through: u128,
    parents: &[usize],
) {
    let colors = [
        t.accent,
        t.function,
        t.literal,
        t.keyword,
        t.number,
        t.type_name,
    ];
    let color = |i: usize| rgb(colors[i % colors.len()]);
    let x = |i: usize| bounds.left() + px(9. + 13. * i as f32);
    let mid = bounds.center().y;
    let stroke = |w: &mut Window, i: usize, top: Pixels, bottom: Pixels| {
        w.paint_quad(fill(
            Bounds::new(point(x(i) - px(1.), top), size(px(2.), bottom - top)),
            color(i),
        ));
    };
    while through != 0 {
        let i = through.trailing_zeros() as usize;
        through &= through - 1;
        stroke(w, i, bounds.top(), bounds.bottom());
    }
    if incoming {
        stroke(w, lane, bounds.top(), mid);
    }
    for &target in parents {
        if lane == target {
            stroke(w, lane, mid, bounds.bottom());
        } else {
            let mut path = PathBuilder::stroke(px(2.));
            path.move_to(point(x(lane), mid));
            path.cubic_bezier_to(
                point(x(target), bounds.bottom()),
                point(x(target), mid),
                point(x(target), mid + px(10.)),
            );
            if let Ok(path) = path.build() {
                w.paint_path(path, color(target));
            }
        }
    }
    let dot = |r: f32| {
        Bounds::new(
            point(x(lane) - px(r), mid - px(r)),
            size(px(2. * r), px(2. * r)),
        )
    };
    w.paint_quad(fill(dot(5.), color(lane)).corner_radii(px(5.)));
    if parents.len() > 1 {
        w.paint_quad(fill(dot(2.5), rgb(t.panel)).corner_radii(px(3.)));
    }
}
