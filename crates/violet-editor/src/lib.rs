//! Native editor viewport and typography.
mod media;
mod viewport;
use gpui::{
    Font, FontFallbacks, FontStyle, FontWeight, StrikethroughStyle, TextRun, UnderlineStyle, font,
    px, rgb,
};
pub use media::*;
use serde::Deserialize;
use std::sync::LazyLock;
pub use viewport::*;
use violet_document::Ink;

pub const CHINESE_FAMILY: &str = "Violet Sans SC";
// One backing object for both GPUI and the standalone diagram renderer.
pub static CHINESE_FACE: &[u8] = include_bytes!("../../../assets/fonts/VioletSansSC-Regular.otf");
pub static UI_FACE: &[u8] = include_bytes!("../../../assets/fonts/VioletUISC-Regular.otf");

#[derive(Copy, Clone, Deserialize, PartialEq)]
pub struct Theme {
    pub dark: bool,
    pub paper: u32,
    pub panel: u32,
    pub raised: u32,
    pub hover: u32,
    pub active: u32,
    pub text: u32,
    pub muted: u32,
    pub faint: u32,
    pub line: u32,
    pub accent: u32,
    pub link: u32,
    pub focus: u32,
    pub selected: u32,
    pub match_bg: u32,
    pub match_current: u32,
    pub success: u32,
    pub warning: u32,
    pub error: u32,
    pub prose: u32,
    pub prose_link: u32,
    pub code: u32,
    pub code_path: u32,
    pub code_option: u32,
    pub keyword: u32,
    pub literal: u32,
    pub number: u32,
    pub function: u32,
    pub type_name: u32,
}
impl Theme {
    pub fn load(dark: bool) -> Self {
        static DARK: LazyLock<Theme> = LazyLock::new(|| {
            toml::from_str(include_str!("../../../assets/themes/graphite-dark.toml")).unwrap()
        });
        static LIGHT: LazyLock<Theme> = LazyLock::new(|| {
            toml::from_str(include_str!("../../../assets/themes/graphite-light.toml")).unwrap()
        });
        if dark { *DARK } else { *LIGHT }
    }
    fn inline_color(&self, text: &str) -> u32 {
        let text = text.trim();
        if text.starts_with("--") && text.as_bytes().get(2).is_some_and(u8::is_ascii_alphabetic) {
            return self.code_option;
        }
        // Be conservative: a dotted name can also be a version or a property.
        const EXTENSIONS: &[&str] = &[
            "json", "toml", "yaml", "yml", "md", "txt", "log", "csv", "rs", "py", "js", "ts", "sh",
            "tex", "pdf",
        ];
        if ["/", "./", "../", "~/"]
            .iter()
            .any(|prefix| text.starts_with(prefix))
        {
            return self.code_path;
        }
        let file = text.rsplit_once('.').is_some_and(|(name, ext)| {
            !name.is_empty() && EXTENSIONS.contains(&ext) && !name.contains(char::is_whitespace)
        });
        if file {
            return self.code_path;
        }
        self.code
    }
    pub fn color(self, ink: Ink) -> u32 {
        match ink {
            Ink::ListMarker => self.muted,
            Ink::Code => self.code,
            Ink::Link => self.link,
            Ink::Muted | Ink::Comment => self.faint,
            Ink::Keyword => self.keyword,
            Ink::Number => self.number,
            Ink::Function => self.function,
            Ink::Type => self.type_name,
            Ink::Literal => self.literal,
            _ => self.text,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markdown_ink_does_not_leak_into_source_or_list_markers() {
        let fonts = Fonts::new(&Typography::default(), &[]);
        for dark in [true, false] {
            let t = Theme::load(dark);
            for plain in [
                "2.1.228",
                "obj.field",
                "--",
                "schema_version = \"1.4\"",
                "a / b",
            ] {
                assert_eq!(t.inline_color(plain), t.code);
            }
            assert_eq!(t.inline_color("--network none"), t.code_option);
            assert_eq!(t.inline_color("数据.json"), t.code_path);
            assert_eq!(
                t.inline_color("/logs/{reward.json, reward.txt}"),
                t.code_path
            );
            assert!(
                fonts
                    .run(4, Ink::ListMarker, false, false, t)
                    .underline
                    .is_none()
            );
            assert!(fonts.run(4, Ink::Link, false, false, t).underline.is_some());
            assert!(fonts.run(4, Ink::Link, true, false, t).underline.is_none());
            assert_eq!(
                fonts.run(4, Ink::Link, true, false, t).color,
                gpui::Hsla::from(rgb(t.link))
            );
        }
    }
}
#[derive(Deserialize, Clone)]
#[serde(default)]
pub struct Typography {
    pub serif: String,
    pub mono: String,
    pub interface: String,
    pub body_size: f32,
    pub code_size: f32,
    pub line_height: f32,
}
impl Default for Typography {
    fn default() -> Self {
        Self {
            serif: "Anthropic Serif Web".into(),
            mono: "Anthropic Mono Variable".into(),
            interface: "Anthropic Sans Web".into(),
            body_size: 19.,
            code_size: 16.,
            line_height: 1.68,
        }
    }
}
#[derive(Clone, PartialEq)]
pub struct Fonts {
    pub serif: Font,
    pub mono: Font,
    pub sans: Font,
    table_bold: Option<&'static str>,
    pub body: f32,
    pub code: f32,
    pub height: f32,
}
impl Fonts {
    pub fn new(t: &Typography, families: &[String]) -> Self {
        // GPUI loads every weight of each fallback family. Choose one CJK face
        // per role and resolve missing primary families before creating runs.
        let available = |name: &str| families.iter().any(|f| f == name);
        let face = |preferred: &str, alternatives: &[&str], chinese: &str| {
            let primary = std::iter::once(preferred)
                .chain(alternatives.iter().copied())
                .find(|name| available(name))
                .unwrap_or(CHINESE_FAMILY);
            let mut face = font(primary.to_owned());
            if primary != CHINESE_FAMILY {
                let mut fallback = Vec::new();
                if primary != chinese && chinese != CHINESE_FAMILY {
                    fallback.push(chinese.into());
                }
                fallback.push(CHINESE_FAMILY.into());
                face.fallbacks = Some(FontFallbacks(fallback.into()));
            }
            face
        };
        let serif_cjk = ["Noto Serif SC", "Noto Serif CJK SC", "SimSun", "宋体"]
            .into_iter()
            .find(|name| available(name))
            .unwrap_or(CHINESE_FAMILY);
        let serif = face(
            &t.serif,
            &[
                "Liberation Serif",
                "DejaVu Serif",
                "Cambria",
                "Times New Roman",
            ],
            serif_cjk,
        );
        let mono = face(
            &t.mono,
            &[
                "DejaVu Sans Mono",
                "Liberation Mono",
                "Cascadia Mono",
                "Consolas",
                "Courier New",
            ],
            CHINESE_FAMILY,
        );
        let mut sans = face(
            &t.interface,
            &["Liberation Sans", "DejaVu Sans", "Segoe UI", "Arial"],
            CHINESE_FAMILY,
        );
        // Common UI glyphs occupy a small contiguous span. Keep the complete
        // bundled face for arbitrary file names, missing glyphs and documents.
        if available("Violet UI SC") && sans.family.as_ref() != CHINESE_FAMILY {
            sans.fallbacks = Some(FontFallbacks(
                vec!["Violet UI SC".into(), CHINESE_FAMILY.into()].into(),
            ));
        }
        // Anthropic Sans Web may only have a regular face. Resolve an alternative
        // for bold headers, but don't load it until a table actually uses it.
        let table_bold = (sans.family.as_ref() == "Anthropic Sans Web")
            .then(|| {
                ["Noto Sans CJK SC", "Liberation Sans", "DejaVu Sans"]
                    .into_iter()
                    .find(|n| available(n))
            })
            .flatten();
        Self {
            serif,
            mono,
            sans,
            table_bold,
            body: t.body_size.clamp(12., 42.),
            code: t.code_size.clamp(10., 32.),
            height: t.line_height.clamp(1.15, 2.5),
        }
    }
    fn table_run(&self, len: usize, ink: Ink, header: bool, theme: Theme) -> TextRun {
        let mut run = self.run(len, ink, false, header, theme);
        if ink != Ink::Code {
            let mut face = self.sans.clone();
            face.style = run.font.style;
            face.weight = run.font.weight;
            if face.weight == FontWeight::BOLD
                && let Some(family) = self.table_bold
            {
                face.family = family.into();
            }
            run.font = face;
        }
        run
    }
    pub fn run(&self, len: usize, ink: Ink, mono: bool, bold: bool, theme: Theme) -> TextRun {
        // An object anchor inherits the paragraph font. A dummy monospace
        // run would otherwise change the line's ascent and descent.
        let mut f = if mono || ink == Ink::Code {
            self.mono.clone()
        } else {
            self.serif.clone()
        };
        if ink == Ink::Strong || bold {
            f.weight = FontWeight::BOLD
        }
        if ink == Ink::Italic {
            f.style = FontStyle::Italic
        }
        TextRun {
            len,
            font: f,
            color: rgb(match ink {
                Ink::Normal if !mono && !bold => theme.prose,
                Ink::Link if !mono => theme.prose_link,
                _ => theme.color(ink),
            })
            .into(),
            background_color: (ink == Ink::Code).then(|| rgb(theme.raised).into()),
            // Source-mode property captures share the link colour but aren't
            // clickable document links.
            underline: (ink == Ink::Link && !mono).then(|| UnderlineStyle {
                thickness: px(1.),
                ..Default::default()
            }),
            strikethrough: (ink == Ink::Strike).then(|| StrikethroughStyle {
                thickness: px(1.),
                ..Default::default()
            }),
        }
    }
}
