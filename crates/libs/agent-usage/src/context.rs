use agent_database::GlobalDatabase;
use vw_api_transport::{ProjectScope, TenantScope};

pub const USAGE_STORE_SCHEMA_KEY: &str = "app-usage-store-v2";

pub fn database(home: &std::path::Path) -> anyhow::Result<GlobalDatabase> {
    GlobalDatabase::for_home(home)
}

pub fn ensure_usage_store_schema(database: &GlobalDatabase) -> anyhow::Result<()> {
    database.initialize_sqlite_schema_once(USAGE_STORE_SCHEMA_KEY, |connection| {
        app_usage_store::store::initialize_usage_store_schema(connection)
            .map_err(|error| anyhow::anyhow!("initialize usage store schema: {error}"))
    })
}

pub fn local_host() -> anyhow::Result<String> {
    Ok(local_app_auth::HOST_ID.to_owned())
}

pub fn local_scope(tenant: TenantScope) -> ProjectScope {
    ProjectScope::new(tenant, vw_api_transport::local_project_id())
        .expect("the built-in local usage key is valid")
}
