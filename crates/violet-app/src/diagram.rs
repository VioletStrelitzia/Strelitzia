//! One bounded, headless render per cache miss. Only pixels cross back into GPUI.
use anyhow::{Result, anyhow, ensure};
use mermaid_rs_renderer::{self as mmd, DiagramKind, LayoutConfig, NodeShape};
use resvg::{tiny_skia, usvg};
use std::io::{self, Read, Write};
use violet_document::{DIAGRAM_LIMIT, DIAGRAM_PIXELS};
use violet_editor::Theme;

fn svg(source: &str, dark: bool) -> Result<String> {
    ensure!(
        !source.contains("%%{") && source.lines().count() <= 192,
        "Unsupported diagram configuration"
    );
    mmd::validator::validate(source)?;
    let mut graph = mmd::parse_mermaid(source)?.graph;
    ensure!(
        graph.nodes.len() <= 128
            && graph.edges.len() <= 256
            && graph.subgraphs.len() <= 32
            && graph.node_links.is_empty(),
        "Unsupported diagram"
    );
    let palette = Theme::load(dark);
    let hex = |c| format!("#{c:06x}");
    let (fill, border, decision, store, guide) = if dark {
        (0x303b43, 0x739bb0, 0x49372f, 0x293f39, 0x646662)
    } else {
        (0xe9f1f6, 0x749ab3, 0xfbe8dc, 0xe1f1eb, 0xb5b6ae)
    };
    if graph.kind == DiagramKind::Flowchart {
        ensure!(!graph.nodes.is_empty(), "Empty diagram");
        for node in graph.nodes.values() {
            let (bg, stroke) = match node.shape {
                NodeShape::Diamond | NodeShape::Hexagon => (decision, palette.accent),
                NodeShape::Cylinder | NodeShape::Stadium | NodeShape::Circle => (store, 0x579b89),
                _ => (fill, border),
            };
            if graph.node_classes.contains_key(&node.id) {
                continue;
            }
            let style = graph.node_styles.entry(node.id.clone()).or_default();
            style.fill.get_or_insert_with(|| hex(bg));
            style.stroke.get_or_insert_with(|| hex(stroke));
            style.stroke_width.get_or_insert(1.25);
        }
    }
    let theme = mmd::Theme {
        font_family: "Violet Sans SC, Noto Sans CJK SC, Liberation Sans, DejaVu Sans, sans-serif"
            .into(),
        font_size: 16.,
        primary_color: hex(fill),
        primary_text_color: hex(palette.text),
        primary_border_color: hex(border),
        line_color: hex(palette.faint),
        secondary_color: hex(store),
        tertiary_color: hex(decision),
        edge_label_background: hex(palette.paper),
        background: hex(palette.paper),
        cluster_background: hex(palette.raised),
        cluster_border: hex(guide),
        sequence_actor_fill: hex(fill),
        sequence_actor_border: hex(border),
        sequence_actor_line: hex(guide),
        sequence_note_fill: hex(decision),
        sequence_note_border: hex(palette.accent),
        sequence_activation_fill: hex(store),
        sequence_activation_border: hex(0x579b89),
        text_color: hex(palette.text),
        pie_title_text_color: hex(palette.text),
        pie_legend_text_color: hex(palette.text),
        pie_colors: [
            0x397d76, 0x47729e, 0xb85b40, 0x8260a4, 0x956427, 0x567e50, 0x90516d, 0x505f85,
            0x50747e, 0xb24a56, 0x725c50, 0x606961,
        ]
        .map(hex),
        pie_section_text_color: hex(0xffffff),
        pie_stroke_color: hex(palette.paper),
        pie_outer_stroke_width: 0.,
        pie_opacity: 1.,
        ..mmd::Theme::modern()
    };
    let mut config = LayoutConfig {
        node_spacing: 32.,
        rank_spacing: 68.,
        node_padding_x: 20.,
        node_padding_y: 12.,
        fast_text_metrics: true,
        ..Default::default()
    };
    if graph.kind == DiagramKind::Mindmap {
        let map = &mut config.mindmap;
        map.root_fill = Some(hex(if dark { 0xa45138 } else { 0x944128 }));
        map.root_text = Some(hex(0xffffff));
        map.section_colors = [fill, store, decision, palette.raised].map(hex).into();
        map.section_label_colors = vec![hex(palette.text); 4];
        map.section_line_colors = [border, 0x579b89, palette.accent, guide].map(hex).into();
        map.edge_color = Some(hex(palette.faint));
        map.edge_depth_base_width = 3.;
        map.edge_depth_step = -0.5;
        map.divider_line_width = 1.;
    }
    let layout = mmd::compute_layout(&graph, &theme, &config);
    let svg = mmd::render_svg(&layout, &theme, &config);
    ensure!(
        svg.len() <= 2 << 20 && !svg.contains("Syntax error in text"),
        "Invalid diagram"
    );
    Ok(svg)
}

pub(super) fn render(args: &[std::ffi::OsString]) -> Result<()> {
    // Invoked before GUI initialization, in the short-lived child only.
    #[cfg(windows)]
    crate::windows_host::limit_renderer()?;
    #[cfg(target_os = "linux")]
    unsafe {
        libc::alarm(3);
        let no_core = libc::rlimit {
            rlim_cur: 0,
            rlim_max: 0,
        };
        ensure!(
            libc::setrlimit(libc::RLIMIT_CORE, &no_core) == 0,
            "Cannot disable diagram core dumps"
        );
        let limit = libc::rlimit {
            rlim_cur: 384 << 20,
            rlim_max: 384 << 20,
        };
        ensure!(
            libc::setrlimit(libc::RLIMIT_AS, &limit) == 0,
            "Diagram limit unavailable"
        );
    }
    let mut data = Vec::new();
    io::stdin()
        .take((DIAGRAM_LIMIT + 2) as u64)
        .read_to_end(&mut data)?;
    ensure!(
        (2..=DIAGRAM_LIMIT + 1).contains(&data.len()),
        "Invalid diagram length"
    );
    let source = std::str::from_utf8(&data[1..])?;
    let svg = svg(source, data[0] != 0)?;
    let mut options = violet_editor::svg_options();
    options.font_family = violet_editor::CHINESE_FAMILY.into();
    let db = options.fontdb_mut();
    db.load_font_source(usvg::fontdb::Source::Binary(std::sync::Arc::new(
        violet_editor::CHINESE_FACE,
    )));
    db.set_sans_serif_family(violet_editor::CHINESE_FAMILY);
    let tree = usvg::Tree::from_str(&svg, &options)?;
    let size = tree.size();
    let (width, height, transform) = if args.is_empty() {
        let scale = 2f32
            .min(2400. / size.width())
            .min(2400. / size.height())
            .min(((DIAGRAM_PIXELS - 5000) as f32 / (size.width() * size.height())).sqrt());
        let width = (size.width() * scale).ceil() as u32;
        let height = (size.height() * scale).ceil() as u32;
        ensure!(
            width
                .checked_mul(height)
                .is_some_and(|n| n <= DIAGRAM_PIXELS),
            "Diagram too large"
        );
        (
            width,
            height,
            tiny_skia::Transform::from_scale(scale, scale),
        )
    } else {
        let mut crop = [0u32; 6];
        ensure!(args.len() == crop.len(), "Invalid tile");
        for (n, arg) in crop.iter_mut().zip(args) {
            *n = arg.to_string_lossy().parse()?;
        }
        let [w, h, x, y, tw, th] = crop;
        ensure!(
            (1..=8192).contains(&w)
                && (1..=8192).contains(&h)
                && (1..=2048).contains(&tw)
                && (1..=2048).contains(&th)
                && x <= w
                && y <= h
                && tw <= w - x
                && th <= h - y,
            "Invalid tile bounds"
        );
        let transform =
            tiny_skia::Transform::from_scale(w as f32 / size.width(), h as f32 / size.height())
                .post_translate(-(x as f32), -(y as f32));
        (tw, th, transform)
    };
    let mut canvas =
        tiny_skia::Pixmap::new(width, height).ok_or_else(|| anyhow!("Invalid diagram size"))?;
    let [_, r, g, b] = Theme::load(data[0] != 0).paper.to_be_bytes();
    canvas.fill(tiny_skia::Color::from_rgba8(r, g, b, 255));
    resvg::render(&tree, transform, &mut canvas.as_mut());
    ensure!(
        !args.is_empty()
            || canvas
                .pixels()
                .iter()
                .any(|p| [p.red(), p.green(), p.blue()] != [r, g, b]),
        "Empty diagram"
    );
    let mut out = io::stdout().lock();
    out.write_all(canvas.data())?;
    out.write_all(&width.to_le_bytes())?;
    out.write_all(&height.to_le_bytes())?;
    Ok(())
}
