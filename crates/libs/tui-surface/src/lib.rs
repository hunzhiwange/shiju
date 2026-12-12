#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct V3Surface;

impl V3Surface {
    #[must_use]
    pub const fn new() -> Self {
        Self
    }
}

pub mod vibe;
