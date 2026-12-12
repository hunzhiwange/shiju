use std::collections::HashMap;
use std::path::PathBuf;

pub use auth_types::Info;

use provider_runtime_paths as global;

fn filepath() -> PathBuf {
    let paths = global::paths();
    auth_file_store::resolve_filepath(&paths.home, &paths.data)
}

pub fn get(provider_id: &str) -> Option<Info> {
    auth_file_store::get_from(&filepath(), provider_id)
}

pub fn all() -> HashMap<String, Info> {
    auth_file_store::all_from(&filepath())
}

#[cfg(test)]
#[path = "auth_tests.rs"]
mod auth_tests;
