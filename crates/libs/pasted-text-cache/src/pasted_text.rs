use std::path::{Path, PathBuf};

#[cfg(not(target_arch = "wasm32"))]
use std::io::Write as _;

pub const PASTED_TEXT_FILE_REFERENCE_THRESHOLD_CHARS: usize = 500;

pub fn cache_large_pasted_text(text: &str) -> std::io::Result<Option<PathBuf>> {
    if text.chars().count() <= PASTED_TEXT_FILE_REFERENCE_THRESHOLD_CHARS {
        return Ok(None);
    }

    #[cfg(not(target_arch = "wasm32"))]
    {
        let mut file = tempfile::Builder::new()
            .prefix("vibewindow-paste-")
            .suffix(".txt")
            .tempfile_in(std::env::temp_dir())?;
        file.write_all(text.as_bytes())?;
        let (_file, path) = file.keep().map_err(|error| error.error)?;
        Ok(Some(path))
    }

    #[cfg(target_arch = "wasm32")]
    {
        Ok(None)
    }
}

pub fn document_reference(path: &Path) -> String {
    format!("[DOCUMENT:{}]", path.display())
}

#[cfg(test)]
#[path = "pasted_text_tests.rs"]
mod tests;
