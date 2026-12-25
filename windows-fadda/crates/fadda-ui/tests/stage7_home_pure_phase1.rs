//! Phase 1 isolated pure geometry tests. No production module registration.
mod layout {
    pub use fadda_ui::layout::{Rect, TextAlign, TextWeight, UiAction};
}
mod state {
    pub use fadda_ui::state::HomeGoal;
}

#[path = "../src/measured_home_geometry.rs"]
mod measured_home_geometry;
#[path = "../src/measured_text_flow.rs"]
mod measured_text_flow;
