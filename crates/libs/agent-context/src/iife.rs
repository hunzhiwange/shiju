pub fn iife<T>(f: impl FnOnce() -> T) -> T {
    f()
}
