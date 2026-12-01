use std::{collections::HashMap, path::Path};

use vw_api_transport::ProjectScope;

#[cfg(test)]
#[path = "recovery_store_tests.rs"]
mod tests;

#[derive(Default)]
struct RecoveryStore {
    records: HashMap<(ProjectScope, String), String>,
}

impl RecoveryStore {
    fn open(_directory: &Path) -> Self {
        Self::default()
    }

    fn create(&mut self, scope: &ProjectScope, id: &str, directory: String) {
        self.records.insert((scope.clone(), id.to_owned()), directory);
    }

    fn get(&self, scope: &ProjectScope, id: &str) -> Option<&String> {
        self.records.get(&(scope.clone(), id.to_owned()))
    }
}
