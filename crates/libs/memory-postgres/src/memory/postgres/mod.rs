mod backend;
mod helpers;
mod memory_impl;
mod tls;

use anyhow::Result;
use helpers::{quote_identifier, validate_identifier};
use parking_lot::Mutex;
use postgres::Client;
use std::sync::Arc;

pub struct PostgresMemory {
    client: Arc<Mutex<Client>>,

    qualified_table: String,
}

impl PostgresMemory {
    pub fn new(
        db_url: &str,
        schema: &str,
        table: &str,
        connect_timeout_secs: Option<u64>,
        tls_mode: bool,
    ) -> Result<Self> {
        validate_identifier(schema, "storage schema")?;
        validate_identifier(table, "storage table")?;

        let schema_ident = quote_identifier(schema);
        let table_ident = quote_identifier(table);
        let qualified_table = format!("{schema_ident}.{table_ident}");

        let client = Self::initialize_client(
            db_url.to_string(),
            connect_timeout_secs,
            tls_mode,
            schema_ident.clone(),
            qualified_table.clone(),
        )?;

        Ok(Self { client: Arc::new(Mutex::new(client)), qualified_table })
    }
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
