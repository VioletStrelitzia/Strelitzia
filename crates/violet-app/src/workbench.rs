//! Host-specific scroll handles are opaque to the layout algorithm.
pub use violet_workbench::layout::{DIVIDER, OUTLINE, RAIL};
pub type Docks = violet_workbench::layout::Docks<gpui::UniformListScrollHandle>;
