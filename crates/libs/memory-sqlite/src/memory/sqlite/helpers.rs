use super::SqliteMemory;
use crate::memory::traits::MemoryCategory;

impl SqliteMemory {
    pub(super) fn category_to_str(cat: &MemoryCategory) -> String {
        match cat {
            MemoryCategory::Core => "core".into(),
            MemoryCategory::Daily => "daily".into(),
            MemoryCategory::Conversation => "conversation".into(),
            MemoryCategory::Custom(name) => name.clone(),
        }
    }

    pub(super) fn str_to_category(s: &str) -> MemoryCategory {
        match s {
            "core" => MemoryCategory::Core,
            "daily" => MemoryCategory::Daily,
            "conversation" => MemoryCategory::Conversation,
            other => MemoryCategory::Custom(other.to_string()),
        }
    }

    pub(super) fn content_hash(text: &str) -> String {
        use sha2::{Digest, Sha256};

        let hash = Sha256::digest(text.as_bytes());
        format!(
            "{:016x}",
            u64::from_be_bytes(hash[..8].try_into().expect("SHA-256 总是产生 >= 8 字节"))
        )
    }
}

#[cfg(test)]
#[path = "helpers_tests.rs"]
mod helpers_tests;
