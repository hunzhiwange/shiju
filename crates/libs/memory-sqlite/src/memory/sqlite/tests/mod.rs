use super::*;
use crate::memory::traits::Memory;
use std::sync::Arc;
use tempfile::TempDir;

fn temp_sqlite() -> (TempDir, SqliteMemory) {
    let tmp = TempDir::new().unwrap();
    let mem = SqliteMemory::new(tmp.path()).unwrap();
    (tmp, mem)
}

mod concurrency;
mod lifecycle;
mod schema;
mod search;
mod sessions;
mod storage;
