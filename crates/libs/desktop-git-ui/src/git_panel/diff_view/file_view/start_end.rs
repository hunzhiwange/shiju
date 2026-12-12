#[derive(Clone, Copy)]
pub struct GapRange {
    pub start_old: usize,

    pub end_old: usize,

    pub start_new: usize,

    pub gap_id: usize,
}
