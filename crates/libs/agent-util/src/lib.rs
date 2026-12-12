pub mod archive;
pub mod credentials;
pub mod filesystem;
pub mod format;
pub mod locale;
pub mod rpc;
pub mod test_capabilities;

#[cfg(test)]
mod channel_log_tests;
#[cfg(test)]
mod archive_tests;
#[cfg(test)]
mod filesystem_tests;
#[cfg(test)]
mod locale_tests;
#[cfg(test)]
mod rpc_tests;
#[cfg(test)]
mod tests;

use std::future::Future;

#[cfg(not(target_arch = "wasm32"))]
pub fn spawn<F>(future: F) -> tokio::task::JoinHandle<F::Output>
where
    F: Future + Send + 'static,
    F::Output: Send + 'static,
{
    tokio::spawn(future)
}

#[cfg(target_arch = "wasm32")]
pub fn spawn<F>(future: F) -> tokio::task::JoinHandle<F::Output>
where
    F: Future + 'static,
    F::Output: 'static,
{
    tokio::task::spawn_local(future)
}

pub fn truncate_with_ellipsis(s: &str, max_chars: usize) -> String {
    match s.char_indices().nth(max_chars) {
        Some((idx, _)) => {
            let truncated = &s[..idx];
            format!("{}...", truncated.trim_end())
        }
        None => s.to_string(),
    }
}

pub fn floor_utf8_char_boundary(s: &str, index: usize) -> usize {
    if index >= s.len() {
        return s.len();
    }

    let mut i = index;
    while i > 0 && !s.is_char_boundary(i) {
        i -= 1;
    }
    i
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MaybeSet<T> {
    Set(T),
    Unset,
    Null,
}
