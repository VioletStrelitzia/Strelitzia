//! Window geometry in logical pixels. Keep the preferred widths when a compact
//! window temporarily needs a drawer, or when switching from search to files.
use super::{PathBuf, Side};
use gpui::UniformListScrollHandle;

pub(super) const RAIL: f32 = 48.;
pub(super) const OUTLINE: f32 = 216.;
pub(super) const DIVIDER: f32 = 3.;

#[derive(Default, Copy, Clone, PartialEq, Debug)]
pub(super) struct Frame {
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

pub(super) struct Docks {
    pub side: Side,
    pub open: bool,
    pub outline: bool,
    pub notes: bool,
    widths: [f32; 6],
    pub frame: Frame,
    peek: bool,
    pub tree_scroll: UniformListScrollHandle,
    pub reveal: Option<PathBuf>,
}

impl Default for Docks {
    fn default() -> Self {
        Self {
            side: Side::Files,
            open: true,
            outline: false,
            notes: false,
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
impl Docks {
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
    let mut d = Docks::default();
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
