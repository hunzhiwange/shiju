use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, bail};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use vw_api_transport::id::TenantScope;

use agent_database::GlobalDatabase;
use agent_database::config::DatabaseProvider;

mod postgres;

use postgres::PostgresGatewaySettingsStore;

const GATEWAY_SETTINGS_SCHEMA: &str = r#"
BEGIN IMMEDIATE;

CREATE TABLE IF NOT EXISTS gateway_settings (
    platform_id TEXT NOT NULL CHECK (trim(platform_id) <> ''),
    company_id TEXT NOT NULL CHECK (trim(company_id) <> ''),
    namespace TEXT NOT NULL CHECK (trim(namespace) <> ''),
    config_key TEXT NOT NULL CHECK (trim(config_key) <> ''),
    payload_json TEXT NOT NULL CHECK (trim(payload_json) <> ''),
    updated_at_ms INTEGER NOT NULL,
    PRIMARY KEY (platform_id, company_id, namespace, config_key)
);

COMMIT;
"#;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GatewaySetting {
    pub config_key: String,
    pub payload_json: String,
}

#[derive(Debug, Clone)]
pub struct GatewaySettingsStore {
    provider: GatewaySettingsStoreProvider,
}

#[derive(Debug, Clone)]
enum GatewaySettingsStoreProvider {
    Sqlite(GlobalDatabase),
    Postgres(PostgresGatewaySettingsStore),
}

impl GatewaySettingsStore {
    pub fn new(database: GlobalDatabase) -> Result<Self> {
        let provider = match database.provider() {
            DatabaseProvider::Sqlite => {
                database.initialize_sqlite_schema_once("gateway_settings", |connection| {
                    connection
                        .execute_batch(GATEWAY_SETTINGS_SCHEMA)
                        .context("initialize SQLite gateway settings schema")?;
                    Ok(())
                })?;
                GatewaySettingsStoreProvider::Sqlite(database)
            }
            DatabaseProvider::Postgres => {
                GatewaySettingsStoreProvider::Postgres(PostgresGatewaySettingsStore::new(database)?)
            }
        };
        Ok(Self { provider })
    }

    #[cfg(target_os = "macos")]
    pub(super) fn uses_postgres(&self) -> bool {
        matches!(self.provider, GatewaySettingsStoreProvider::Postgres(_))
    }

    pub fn read_existing(
        database: &GlobalDatabase,
        tenant: &TenantScope,
        namespace: &str,
        config_key: &str,
    ) -> Result<Option<String>> {
        validate_identifier(namespace, "gateway settings namespace")?;
        validate_identifier(config_key, "gateway settings config key")?;
        match database.provider() {
            DatabaseProvider::Sqlite => database.with_sqlite_connection(|connection| {
                let mut statement = connection.prepare_cached(
                    "SELECT payload_json FROM gateway_settings
                     WHERE platform_id = ?1 AND company_id = ?2
                       AND namespace = ?3 AND config_key = ?4",
                )?;
                statement
                    .query_row(
                        params![
                            tenant.platform_id().as_ref(),
                            tenant.company_id().as_ref(),
                            namespace,
                            config_key,
                        ],
                        |row| row.get(0),
                    )
                    .optional()
                    .context("observe existing tenant setting")
            }),
            DatabaseProvider::Postgres => {
                PostgresGatewaySettingsStore::read_existing(database, tenant, namespace, config_key)
            }
        }
    }
    pub fn get(
        &self,
        tenant: &TenantScope,
        namespace: &str,
        config_key: &str,
    ) -> Result<Option<String>> {
        validate_identifier(namespace, "gateway settings namespace")?;
        validate_identifier(config_key, "gateway settings config key")?;

        match &self.provider {
            GatewaySettingsStoreProvider::Sqlite(database) => {
                database.with_sqlite_connection(|connection| {
                    get_sqlite(connection, tenant, namespace, config_key)
                })
            }
            GatewaySettingsStoreProvider::Postgres(store) => {
                store.get(tenant, namespace, config_key)
            }
        }
    }

    pub fn upsert(
        &self,
        tenant: &TenantScope,
        namespace: &str,
        config_key: &str,
        payload_json: &str,
    ) -> Result<()> {
        (|| -> Result<_> {
            validate_identifier(namespace, "gateway settings namespace")?;
            validate_identifier(config_key, "gateway settings config key")?;
            validate_identifier(payload_json, "gateway settings payload")?;

            let updated_at_ms = current_timestamp_ms()?;
            match &self.provider {
                GatewaySettingsStoreProvider::Sqlite(database) => {
                    database.with_sqlite_connection(|connection| {
                        upsert_sqlite(
                            connection,
                            tenant,
                            namespace,
                            config_key,
                            payload_json,
                            updated_at_ms,
                        )
                    })
                }
                GatewaySettingsStoreProvider::Postgres(store) => {
                    store.upsert(tenant, namespace, config_key, payload_json, updated_at_ms)
                }
            }
        })()?;
        crate::change_events::committed(tenant, namespace);
        Ok(())
    }

    pub fn update<T>(
        &self,
        tenant: &TenantScope,
        namespace: &str,
        config_key: &str,
        update: impl FnOnce(Option<&str>) -> Result<(T, Option<String>)>,
    ) -> Result<T> {
        let mut changed = false;
        let result = (|| -> Result<_> {
            validate_identifier(namespace, "gateway settings namespace")?;
            validate_identifier(config_key, "gateway settings config key")?;
            let update = |current: Option<&str>| {
                let (result, replacement) = update(current)?;
                changed = replacement.as_deref().is_some_and(|value| Some(value) != current);
                Ok((result, replacement))
            };
            let database = match &self.provider {
                GatewaySettingsStoreProvider::Sqlite(database) => database,
                GatewaySettingsStoreProvider::Postgres(store) => {
                    return store.update(tenant, namespace, config_key, update);
                }
            };

            database.with_sqlite_transaction(TransactionBehavior::Immediate, |transaction| {
                let current = get_sqlite(transaction, tenant, namespace, config_key)?;
                let (result, replacement) = update(current.as_deref())?;
                if let Some(payload) = replacement {
                    validate_identifier(&payload, "gateway settings payload")?;
                    upsert_sqlite(
                        transaction,
                        tenant,
                        namespace,
                        config_key,
                        &payload,
                        current_timestamp_ms()?,
                    )?;
                }
                Ok(result)
            })
        })()?;
        if changed {
            crate::change_events::committed(tenant, namespace);
        }
        Ok(result)
    }

    pub fn insert_if_absent(
        &self,
        tenant: &TenantScope,
        namespace: &str,
        config_key: &str,
        payload_json: &str,
    ) -> Result<bool> {
        let result = (|| -> Result<_> {
            validate_identifier(namespace, "gateway settings namespace")?;
            validate_identifier(config_key, "gateway settings config key")?;
            validate_identifier(payload_json, "gateway settings payload")?;
            let updated_at_ms = current_timestamp_ms()?;
            match &self.provider {
                GatewaySettingsStoreProvider::Sqlite(database) => {
                    database.with_sqlite_connection(|connection| {
                        insert_sqlite_if_absent(
                            connection,
                            tenant,
                            namespace,
                            config_key,
                            payload_json,
                            updated_at_ms,
                        )
                    })
                }
                GatewaySettingsStoreProvider::Postgres(store) => store.insert_if_absent(
                    tenant,
                    namespace,
                    config_key,
                    payload_json,
                    updated_at_ms,
                ),
            }
        })()?;
        if result {
            crate::change_events::committed(tenant, namespace);
        }
        Ok(result)
    }

    pub fn initialize_default(
        &self,
        tenant: &TenantScope,
        (marker_namespace, marker_key): (&str, &str),
        namespace: &str,
        row: &GatewaySetting,
    ) -> Result<()> {
        validate_identifier(marker_namespace, "gateway settings marker namespace")?;
        validate_identifier(marker_key, "gateway settings marker key")?;
        validate_identifier(namespace, "gateway settings namespace")?;
        validate_identifier(&row.config_key, "gateway settings config key")?;
        validate_identifier(&row.payload_json, "gateway settings payload")?;
        let now = current_timestamp_ms()?;
        let inserted = match &self.provider {
            GatewaySettingsStoreProvider::Sqlite(database) => {
                database.with_sqlite_transaction(TransactionBehavior::Immediate, |tx| {
                    if !insert_sqlite_if_absent(
                        tx,
                        tenant,
                        marker_namespace,
                        marker_key,
                        "true",
                        now,
                    )? {
                        return Ok(false);
                    }
                    insert_sqlite_if_absent(
                        tx,
                        tenant,
                        namespace,
                        &row.config_key,
                        &row.payload_json,
                        now,
                    )
                })?
            }
            GatewaySettingsStoreProvider::Postgres(store) => store.initialize_default(
                tenant,
                (marker_namespace, marker_key),
                namespace,
                row,
                now,
            )?,
        };
        if inserted {
            crate::change_events::committed(tenant, namespace);
        }
        Ok(())
    }

    pub fn compare_exchange(
        &self,
        tenant: &TenantScope,
        namespace: &str,
        config_key: &str,
        expected: &str,
        payload_json: &str,
    ) -> Result<bool> {
        let result = (|| -> Result<_> {
            validate_identifier(namespace, "gateway settings namespace")?;
            validate_identifier(config_key, "gateway settings config key")?;
            validate_identifier(payload_json, "gateway settings payload")?;
            let updated_at_ms = current_timestamp_ms()?;
            match &self.provider {
                GatewaySettingsStoreProvider::Sqlite(database) => {
                    database.with_sqlite_connection(|connection| {
                        let mut statement = connection.prepare_cached(
                            "UPDATE gateway_settings SET payload_json = ?5, updated_at_ms = ?6
                             WHERE platform_id = ?1 AND company_id = ?2 AND namespace = ?3
                               AND config_key = ?4 AND payload_json = ?7",
                        )?;
                        let changed = statement
                            .execute(params![
                                tenant.platform_id().as_ref(),
                                tenant.company_id().as_ref(),
                                namespace,
                                config_key,
                                payload_json,
                                updated_at_ms,
                                expected
                            ])
                            .context("conditionally update tenant SQLite gateway setting")?;
                        Ok(changed == 1)
                    })
                }
                GatewaySettingsStoreProvider::Postgres(store) => store.compare_exchange(
                    tenant,
                    namespace,
                    config_key,
                    expected,
                    payload_json,
                    updated_at_ms,
                ),
            }
        })()?;
        if result {
            crate::change_events::committed(tenant, namespace);
        }
        Ok(result)
    }

    pub fn compare_delete(
        &self,
        tenant: &TenantScope,
        namespace: &str,
        config_key: &str,
        expected: &str,
    ) -> Result<bool> {
        let result = (|| -> Result<_> {
            validate_identifier(namespace, "gateway settings namespace")?;
            validate_identifier(config_key, "gateway settings config key")?;
            match &self.provider {
                GatewaySettingsStoreProvider::Sqlite(database) => {
                    database.with_sqlite_connection(|connection| {
                        let mut statement = connection.prepare_cached(
                            "DELETE FROM gateway_settings
                             WHERE platform_id = ?1 AND company_id = ?2
                               AND namespace = ?3 AND config_key = ?4 AND payload_json = ?5",
                        )?;
                        Ok(statement.execute(params![
                            tenant.platform_id().as_ref(),
                            tenant.company_id().as_ref(),
                            namespace,
                            config_key,
                            expected
                        ])? == 1)
                    })
                }
                GatewaySettingsStoreProvider::Postgres(store) => {
                    store.compare_delete(tenant, namespace, config_key, expected)
                }
            }
        })()?;
        if result {
            crate::change_events::committed(tenant, namespace);
        }
        Ok(result)
    }

    pub fn delete(&self, tenant: &TenantScope, namespace: &str, config_key: &str) -> Result<bool> {
        let result = (|| -> Result<_> {
            validate_identifier(namespace, "gateway settings namespace")?;
            validate_identifier(config_key, "gateway settings config key")?;

            match &self.provider {
                GatewaySettingsStoreProvider::Sqlite(database) => {
                    database.with_sqlite_connection(|connection| {
                        let mut statement = connection.prepare_cached(
                            "DELETE FROM gateway_settings
                             WHERE platform_id = ?1 AND company_id = ?2
                               AND namespace = ?3 AND config_key = ?4",
                        )?;
                        let changed = statement
                            .execute(params![
                                tenant.platform_id().as_ref(),
                                tenant.company_id().as_ref(),
                                namespace,
                                config_key,
                            ])
                            .context("delete tenant SQLite gateway setting")?;
                        Ok(changed == 1)
                    })
                }
                GatewaySettingsStoreProvider::Postgres(store) => {
                    store.delete(tenant, namespace, config_key)
                }
            }
        })()?;
        if result {
            crate::change_events::committed(tenant, namespace);
        }
        Ok(result)
    }

    pub fn list_existing(
        database: &GlobalDatabase,
        tenant: &TenantScope,
        namespace: &str,
    ) -> Result<Vec<GatewaySetting>> {
        validate_identifier(namespace, "gateway settings namespace")?;
        match database.provider() {
            DatabaseProvider::Sqlite => database.with_sqlite_connection(|connection| {
                let mut statement = connection.prepare_cached(
                    "SELECT config_key, payload_json
                     FROM gateway_settings
                     WHERE platform_id = ?1 AND company_id = ?2 AND namespace = ?3
                     ORDER BY config_key",
                )?;
                statement
                    .query_map(
                        params![
                            tenant.platform_id().as_ref(),
                            tenant.company_id().as_ref(),
                            namespace
                        ],
                        |row| {
                            Ok(GatewaySetting {
                                config_key: row.get(0)?,
                                payload_json: row.get(1)?,
                            })
                        },
                    )?
                    .collect::<rusqlite::Result<Vec<_>>>()
                    .context("observe existing tenant settings")
            }),
            DatabaseProvider::Postgres => {
                PostgresGatewaySettingsStore::list_existing(database, tenant, namespace)
            }
        }
    }
    pub fn list(&self, tenant: &TenantScope, namespace: &str) -> Result<Vec<GatewaySetting>> {
        validate_identifier(namespace, "gateway settings namespace")?;

        match &self.provider {
            GatewaySettingsStoreProvider::Sqlite(database) => {
                database.with_sqlite_connection(|connection| {
                    let mut statement = connection.prepare_cached(
                        "SELECT config_key, payload_json
                         FROM gateway_settings
                         WHERE platform_id = ?1 AND company_id = ?2 AND namespace = ?3
                         ORDER BY config_key",
                    )?;
                    statement
                        .query_map(
                            params![
                                tenant.platform_id().as_ref(),
                                tenant.company_id().as_ref(),
                                namespace,
                            ],
                            |row| {
                                Ok(GatewaySetting {
                                    config_key: row.get(0)?,
                                    payload_json: row.get(1)?,
                                })
                            },
                        )?
                        .collect::<rusqlite::Result<Vec<_>>>()
                        .context("list tenant SQLite gateway settings")
                })
            }
            GatewaySettingsStoreProvider::Postgres(store) => store.list(tenant, namespace),
        }
    }
}

fn get_sqlite(
    connection: &Connection,
    tenant: &TenantScope,
    namespace: &str,
    config_key: &str,
) -> Result<Option<String>> {
    let mut statement = connection.prepare_cached(
        "SELECT payload_json
         FROM gateway_settings
         WHERE platform_id = ?1 AND company_id = ?2
           AND namespace = ?3 AND config_key = ?4",
    )?;
    statement
        .query_row(
            params![
                tenant.platform_id().as_ref(),
                tenant.company_id().as_ref(),
                namespace,
                config_key
            ],
            |row| row.get(0),
        )
        .optional()
        .context("read tenant SQLite gateway setting")
}

fn insert_sqlite_if_absent(
    connection: &Connection,
    tenant: &TenantScope,
    namespace: &str,
    config_key: &str,
    payload_json: &str,
    updated_at_ms: i64,
) -> Result<bool> {
    let mut statement = connection.prepare_cached(
        "INSERT INTO gateway_settings (
            platform_id, company_id, namespace, config_key, payload_json, updated_at_ms
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT (platform_id, company_id, namespace, config_key) DO NOTHING",
    )?;
    let changed = statement
        .execute(params![
            tenant.platform_id().as_ref(),
            tenant.company_id().as_ref(),
            namespace,
            config_key,
            payload_json,
            updated_at_ms,
        ])
        .context("insert tenant SQLite gateway setting")?;
    Ok(changed == 1)
}

fn upsert_sqlite(
    connection: &Connection,
    tenant: &TenantScope,
    namespace: &str,
    config_key: &str,
    payload_json: &str,
    updated_at_ms: i64,
) -> Result<()> {
    let mut statement = connection.prepare_cached(
        "INSERT INTO gateway_settings (
             platform_id, company_id, namespace, config_key, payload_json, updated_at_ms
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT (platform_id, company_id, namespace, config_key) DO UPDATE SET
             payload_json = excluded.payload_json,
             updated_at_ms = excluded.updated_at_ms",
    )?;
    statement
        .execute(params![
            tenant.platform_id().as_ref(),
            tenant.company_id().as_ref(),
            namespace,
            config_key,
            payload_json,
            updated_at_ms,
        ])
        .context("upsert tenant SQLite gateway setting")?;
    Ok(())
}

fn validate_identifier(value: &str, label: &str) -> Result<()> {
    if value.trim().is_empty() {
        bail!("{label} must not be empty");
    }
    Ok(())
}

fn current_timestamp_ms() -> Result<i64> {
    let elapsed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .context("system clock is before Unix epoch")?;
    i64::try_from(elapsed.as_millis()).context("system timestamp exceeds database integer range")
}
