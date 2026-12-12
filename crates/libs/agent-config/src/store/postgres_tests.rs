use anyhow::Result;
use vw_api_transport::id::TenantScope;

use crate::store::SystemConfigStore;

#[test]
fn postgres_system_config_store_upserts_and_isolates_tenants() -> Result<()> {
    let fixture = agent_database::test_support::postgres_test_database!();
    let store = SystemConfigStore::new(fixture.database().clone())?;
    let tenant_a = TenantScope::new("platform-a", "company-a")?;
    let tenant_b = TenantScope::new("platform-a", "company-b")?;

    assert_eq!(store.get(&tenant_a)?, None);
    assert_eq!(store.get(&tenant_b)?, None);

    store.upsert(&tenant_a, r#"{"version":1}"#)?;
    store.upsert(&tenant_b, r#"{"tenant":"b"}"#)?;
    store.upsert(&tenant_a, r#"{"version":2}"#)?;

    assert_eq!(store.get(&tenant_a)?.as_deref(), Some(r#"{"version":2}"#));
    assert_eq!(store.get(&tenant_b)?.as_deref(), Some(r#"{"tenant":"b"}"#));
    fixture.cleanup()?;
    Ok(())
}
