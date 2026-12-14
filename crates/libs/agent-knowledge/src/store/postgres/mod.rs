mod cache;
mod chunks;
mod datasets;
mod documents;
mod indexing;
mod retrieval;
mod schema;

use anyhow::Result;

use agent_database::GlobalDatabase;

#[derive(Debug, Clone)]
pub struct PostgresKnowledgeStore {
    database: GlobalDatabase,
}

impl PostgresKnowledgeStore {
    pub fn new(database: GlobalDatabase) -> Result<Self> {
        schema::initialize_schema(&database)?;
        Ok(Self { database })
    }
}

#[cfg(test)]
#[path = "mod_tests.rs"]
mod tests;
