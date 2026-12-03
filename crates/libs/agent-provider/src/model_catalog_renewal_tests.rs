use super::*;

const TTL: Duration = Duration::from_secs(300);
const RETRY: Duration = Duration::from_secs(15);

fn key() -> ConnectionCatalogKey {
    ConnectionCatalogKey {
        scope: TenantScope::new("tenant", "user").unwrap(),
        host: "local".into(),
        directory: "/workspace".into(),
        provider_id: "manual".into(),
        connection_id: "selected".into(),
        method_id: "api-key".into(),
        binding_revision: "1:1".into(),
        endpoint_revision: Some(("https://fixture.invalid/v1".into(), "openai".into())),
    }
}

#[test]
fn renews_at_exactly_300_seconds_and_only_publishes_the_new_grant() {
    let cache = ConnectionCatalogCache::default();
    let key = key();
    cache.begin(key.clone()).unwrap().finish(Some(AuthorizedModels {
        model_ids: BTreeSet::from(["old".to_owned()]),
        ..AuthorizedModels::default()
    }));
    let checked = cache.read(&key).unwrap().checked_at.unwrap();
    let expires = checked + TTL;
    assert!(cache.begin_renewal_at(key.clone(), expires - Duration::from_nanos(1), TTL, RETRY).is_none());

    let renewal = cache.begin_renewal_at(key.clone(), expires, TTL, RETRY).unwrap();
    assert!(cache.read(&key).unwrap().models.is_none());
    assert!(cache.begin_renewal_at(key.clone(), expires, TTL, RETRY).is_none());
    assert!(renewal.finish(Some(AuthorizedModels {
        model_ids: BTreeSet::from(["current".to_owned()]),
        ..AuthorizedModels::default()
    })));
    assert_eq!(cache.read(&key).unwrap().models.unwrap().model_ids, BTreeSet::from(["current".to_owned()]));
}

#[test]
fn renewal_rejects_wrong_scope_revision_and_endpoint_and_cannot_restore_revocation() {
    let cache = ConnectionCatalogCache::default();
    let key = key();
    cache.begin(key.clone()).unwrap().finish(Some(AuthorizedModels::default()));
    let expires = cache.read(&key).unwrap().checked_at.unwrap() + TTL;
    for changed in [
        ConnectionCatalogKey { scope: TenantScope::new("other", "user").unwrap(), ..key.clone() },
        ConnectionCatalogKey { directory: "/other".into(), ..key.clone() },
        ConnectionCatalogKey { connection_id: "other".into(), ..key.clone() },
        ConnectionCatalogKey { binding_revision: "2:1".into(), ..key.clone() },
        ConnectionCatalogKey {
            endpoint_revision: Some(("https://other.invalid/v1".into(), "openai".into())),
            ..key.clone()
        },
    ] {
        assert!(cache.begin_renewal_at(changed, expires, TTL, RETRY).is_none());
    }

    let renewal = cache.begin_renewal_at(key.clone(), expires, TTL, RETRY).unwrap();
    cache.invalidate(&key);
    assert!(!renewal.finish(Some(AuthorizedModels::default())));
    assert!(cache.begin_renewal_at(key, expires, TTL, RETRY).is_none());
}

#[test]
fn renewal_failure_drops_old_models_and_never_authorizes_a_cold_key() {
    let cache = ConnectionCatalogCache::default();
    let key = key();
    cache.begin(key.clone()).unwrap().finish(None);
    let failed_at = cache.read(&key).unwrap().checked_at.unwrap();
    assert!(cache.begin_renewal_at(key.clone(), failed_at + RETRY, TTL, RETRY).is_none());

    cache.begin(key.clone()).unwrap().finish(Some(AuthorizedModels::default()));
    let expires = cache.read(&key).unwrap().checked_at.unwrap() + TTL;
    cache.begin_renewal_at(key.clone(), expires, TTL, RETRY).unwrap().finish(None);
    let failed = cache.read(&key).unwrap();
    assert!(failed.models.is_none());
    let failed_at = failed.checked_at.unwrap();
    assert!(cache.begin_renewal_at(key.clone(), failed_at, TTL, RETRY).is_none());
    assert!(cache.begin_renewal_at(key, failed_at + RETRY, TTL, RETRY).is_some());
}
