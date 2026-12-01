use super::*;

#[test]
fn workbench_recovery_store_reopens_same_database() {
    let state = tempfile::tempdir().unwrap();
    let scope = ProjectScope::for_default_tenant("project".into()).unwrap();
    let directory = state.path().canonicalize().unwrap().into_os_string().into_string().unwrap();
    {
        let mut store = RecoveryStore::open(state.path());
        store.create(&scope, "session", directory.clone());
    }

    let store = RecoveryStore::open(state.path());
    assert_eq!(store.get(&scope, "session"), Some(&directory));
}
