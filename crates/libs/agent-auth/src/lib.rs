pub use auth_types::{ApiInfo, Info, OAUTH_DUMMY_KEY};

use agent_paths as global;
use std::collections::HashMap;
use std::path::PathBuf;

fn filepath() -> PathBuf {
    let paths = global::paths();
    auth_file_store::resolve_filepath(&paths.home, &paths.data)
}

#[cfg(test)]
#[path = "mod_tests.rs"]
mod mod_tests;

pub fn get(provider_id: &str) -> Option<Info> {
    auth_file_store::get_from(&filepath(), provider_id)
}

pub fn all() -> HashMap<String, Info> {
    auth_file_store::all_from(&filepath())
}

pub fn set(key: &str, info: &Info) -> Result<(), std::io::Error> {
    auth_file_store::set_to(&filepath(), key, info)
}

pub fn remove(key: &str) -> Result<(), std::io::Error> {
    auth_file_store::remove_from(&filepath(), key)
}
