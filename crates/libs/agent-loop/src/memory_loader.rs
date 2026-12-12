use agent_memory::{self as memory, Memory};
use async_trait::async_trait;
use std::fmt::Write;

#[cfg(not(target_arch = "wasm32"))]
pub trait MemoryLoaderBounds: Send + Sync {}
#[cfg(not(target_arch = "wasm32"))]
impl<T: Send + Sync> MemoryLoaderBounds for T {}

#[cfg(target_arch = "wasm32")]
pub trait MemoryLoaderBounds {}
#[cfg(target_arch = "wasm32")]
impl<T> MemoryLoaderBounds for T {}

#[cfg_attr(target_arch = "wasm32", async_trait(?Send))]
#[cfg_attr(not(target_arch = "wasm32"), async_trait)]
pub trait MemoryLoader: MemoryLoaderBounds {
    async fn load_context(&self, memory: &dyn Memory, user_message: &str)
    -> anyhow::Result<String>;
}

pub struct DefaultMemoryLoader {
    limit: usize,
    min_relevance_score: f64,
}

impl Default for DefaultMemoryLoader {
    fn default() -> Self {
        Self { limit: 5, min_relevance_score: 0.4 }
    }
}

impl DefaultMemoryLoader {
    pub fn new(limit: usize, min_relevance_score: f64) -> Self {
        Self { limit: limit.max(1), min_relevance_score }
    }
}

#[cfg_attr(target_arch = "wasm32", async_trait(?Send))]
#[cfg_attr(not(target_arch = "wasm32"), async_trait)]
impl MemoryLoader for DefaultMemoryLoader {
    async fn load_context(
        &self,
        memory: &dyn Memory,
        user_message: &str,
    ) -> anyhow::Result<String> {
        let entries = memory.recall(user_message, self.limit, None).await?;

        if entries.is_empty() {
            return Ok(String::new());
        }

        let mut context = String::from("[Memory context]\n");

        for entry in entries {
            if memory::is_assistant_autosave_key(&entry.key) {
                continue;
            }

            if let Some(score) = entry.score
                && score < self.min_relevance_score {
                    continue;
                }

            let _ = writeln!(context, "- {}: {}", entry.key, entry.content);
        }

        if context == "[Memory context]\n" {
            return Ok(String::new());
        }

        context.push('\n');
        Ok(context)
    }
}

#[cfg(test)]
#[path = "memory_loader_tests.rs"]
mod memory_loader_tests;
#[cfg(test)]
#[path = "tests/memory_loader.rs"]
mod tests;
