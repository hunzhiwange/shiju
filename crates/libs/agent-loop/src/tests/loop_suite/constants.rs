use crate::core::constants::{DEFAULT_MAX_ITERATIONS, DEFAULT_MAX_HISTORY_MESSAGES};

const _: () = {
    assert!(DEFAULT_MAX_ITERATIONS > 0);

    assert!(DEFAULT_MAX_HISTORY_MESSAGES > 0);
};

#[test]
fn constants_bounds_are_compile_time_checked() {
}
