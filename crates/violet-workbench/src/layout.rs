//! Window geometry in logical pixels. Keep the preferred widths when a compact
//! window temporarily needs a drawer, or when switching from search to files.
use std::path::PathBuf;
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Side {
    Files,
    Review,
    Memory,
    Modules,
    Git,
    History,
    Remote,
}
pub const RAIL: f32 = 48.;
pub const OUTLINE: f32 = 216.;
pub const DIVIDER: f32 = 3.;

#[derive(Default, Copy, Clone, PartialEq, Debug)]
pub struct Frame {
    pub width: f32,
    pub height: f32,
    pub rail: f32,
    pub left: f32,
    pub center: f32,
    pub left_docked: bool,
    pub left_floating: bool,
    pub right_docked: bool,
    pub right_floating: bool,
}

pub struct Docks<H> {
    pub side: Side,
    pub open: bool,
    pub outline: bool,
    pub notes: bool,
    pub note_scroll: Option<H>,
    widths: [f32; 6],
    pub frame: Frame,
    peek: bool,
    pub tree_scroll: H,
    pub reveal: Option<PathBuf>,
}

impl<H: Default> Default for Docks<H> {
    fn default() -> Self {
        Self {
            side: Side::Files,
            open: true,
            outline: false,
            notes: false,
            note_scroll: None,
            widths: [232., 350., 300., 296., 324., 315.],
            peek: false,
            frame: Frame::default(),
            tree_scroll: Default::default(),
            reveal: None,
        }
    }
}

impl Side {
    fn group(self) -> usize {
        match self {
            Self::Files => 0,
            Self::Review => 1,
            Self::Git | Self::History => 2,
            Self::Remote => 3,
            Self::Modules => 4,
            Self::Memory => 5,
        }
    }
    fn minimum(self) -> f32 {
        match self {
            Self::Files => 190.,
            Self::Review => 312.,
            Self::Remote => 244.,
            Self::Git | Self::History => 218.,
            Self::Memory | Self::Modules => 310.,
        }
    }
}
impl<H> Docks<H> {
    pub fn visible(&self) -> bool {
        self.frame.left_docked || self.frame.left_floating
    }
    pub fn show(&mut self, side: Side) {
        self.side = side;
        self.open = true;
        self.peek = true;
    }
    pub fn toggle_left(&mut self) {
        if self.visible() {
            self.open = false;
            self.peek = false;
        } else {
            self.show(self.side);
        }
    }
    pub fn toggle_outline(&mut self) {
        self.outline = !self.outline;
        self.peek = false;
    }
    pub fn close_left_drawer(&mut self) {
        self.peek = false;
    }
    pub fn close_drawers(&mut self) {
        self.peek = false;
        if self.frame.right_floating {
            self.outline = false
        }
    }
    pub fn resize(&mut self, x: f32) {
        let minimum = self.side.minimum();
        let max = (self.frame.width * 0.46).max(minimum);
        self.widths[self.side.group()] = (x - self.frame.rail).clamp(minimum, max);
    }
    /// A reading pane can remain useful at a narrower measure. Keep the
    /// note drawer off the text and annotation buttons whenever possible.
    pub fn dock_reader(&mut self) -> Frame {
        if self.frame.right_floating && self.frame.center >= OUTLINE + 430. {
            self.frame.right_floating = false;
            self.frame.right_docked = true;
            self.frame.center -= OUTLINE;
        }
        self.frame
    }
    pub fn layout(
        &mut self,
        width: f32,
        height: f32,
        split: bool,
        zen: bool,
        reviewing: bool,
    ) -> Frame {
        let rail = if zen { 0. } else { RAIL };
        let available = width - rail;
        let want = if split { 840. } else { 640. };
        let left = self.widths[self.side.group()].min(available - 18.);
        let present = self.open && (!zen || reviewing);
        let left_docked = present && available - left - DIVIDER >= want;
        let center = available - if left_docked { left + DIVIDER } else { 0. };
        if self.side == Side::Modules && self.frame.left_docked && !left_docked && present {
            // A focused installation must not disappear during a resize.
            self.peek = true;
        }
        if left_docked || !present {
            self.peek = false;
        }
        let left_floating = present && !left_docked && (self.peek || reviewing);
        let right_docked = self.outline && !zen && center - OUTLINE >= want;
        let right_floating = self.outline && !zen && !right_docked && !left_floating;
        let center = center - if right_docked { OUTLINE } else { 0. };
        self.frame = Frame {
            width,
            height,
            rail,
            left,
            center,
            left_docked,
            left_floating,
            right_docked,
            right_floating,
        };
        self.frame
    }
}

#[test]
fn drawers_do_not_consume_document_space_or_change_preferred_widths() {
    let mut d = Docks::<()>::default();
    d.toggle_outline();
    let expanded = d.layout(1280., 840., false, false, false);
    assert!(expanded.left_docked && expanded.right_docked);
    d.show(Side::Review);
    let two = d.layout(1280., 840., true, false, false);
    assert!(two.right_floating && two.center >= 840.);
    d.resize(428.);
    d.show(Side::Files);
    assert_eq!(d.layout(1280., 840., false, false, false), expanded);
    d.show(Side::Review);
    let narrow = d.layout(520., 320., false, false, true);
    assert!(narrow.left_floating && !narrow.right_floating && narrow.left == 380.);
    assert_eq!(d.layout(520., 320., false, true, false).center, 520.);
}

#[test]
fn reading_and_module_controls_survive_compact_windows() {
    let mut docks = Docks::<()>::default();
    docks.show(Side::Modules);
    assert!(docks.layout(1250., 820., false, false, false).left_docked);
    assert!(docks.layout(750., 560., false, false, false).left_floating);
    docks.close_left_drawer();
    docks.outline = true;
    docks.layout(750., 560., false, false, false);
    let frame = docks.dock_reader();
    assert!(frame.right_docked && !frame.right_floating && frame.center >= 430.);
    docks.layout(540., 400., false, false, false);
    assert!(docks.dock_reader().right_floating);
}
