//! 验证项目存储的租户隔离、事务回滚、约束和后端一致性。

use anyhow::Result;
use rusqlite::Connection;
use {
    vw_api_transport::id::DEFAULT_COMPANY_ID,
    vw_api_transport::id::DEFAULT_PLATFORM_ID,
    vw_api_transport::id::ProjectId,
    vw_api_transport::id::ProjectScope,
    vw_api_transport::id::TenantScope,
    vw_api_transport::id::UserId,
};
use project_types::{
    Commands, Icon, Info, ProjectVisibility, TimeInfo, UpdateProjectAccessRequest, Vcs,
    WorkProjectPriority, WorkProjectProperties, WorkProjectPropertyChange, WorkProjectStatus,
};

use super::{AccessUpdate, ProjectStore};
use agent_database::GlobalDatabase;
use agent_database::config::DatabaseProvider;

#[derive(Debug, PartialEq, Eq)]
struct SeedCatalog {
    platforms: Vec<(String, String)>,
    companies: Vec<(String, String, String)>,
}

#[test]
fn project_store_initializes_default_platform_and_company() -> Result<()> {
    let temp_dir = tempfile::tempdir()?;
    let database_path = temp_dir.path().join("global").join("_index.sqlite3");
    let sqlite_database = GlobalDatabase::new(&database_path)?;
    ProjectStore::new(sqlite_database.clone())?;

    let connection = Connection::open(&database_path)?;
    assert_sqlite_object_exists(&connection, "table", "platform")?;
    assert_sqlite_object_exists(&connection, "table", "company")?;
    assert_sqlite_object_exists(&connection, "table", "projects")?;
    assert_sqlite_object_exists(&connection, "index", "idx_projects_tenant_worktree")?;
    assert_eq!(
        project_columns(&connection)?,
        vec![
            "platform_id",
            "company_id",
            "project_id",
            "worktree",
            "vcs",
            "name",
            "icon_json",
            "commands_json",
            "created_at_ms",
            "updated_at_ms",
            "initialized_at_ms",
            "sandboxes_json",
        ]
    );

    let expected = expected_seed_catalog();
    let sqlite_seed_catalog = load_seed_catalog(&sqlite_database)?;
    assert_eq!(sqlite_seed_catalog, expected);
    rename_default_seed_entries(&sqlite_database)?;
    ProjectStore::new(sqlite_database.clone())?;
    assert_default_seed_names_are_preserved(&sqlite_database)?;

    let postgres_fixture = agent_database::test_support::postgres_test_database!();
    let postgres_database = postgres_fixture.database().clone();
    ProjectStore::new(postgres_database.clone())?;
    let postgres_seed_catalog = load_seed_catalog(&postgres_database)?;
    assert_eq!(postgres_seed_catalog, expected);
    assert_eq!(postgres_seed_catalog, sqlite_seed_catalog);
    rename_default_seed_entries(&postgres_database)?;
    ProjectStore::new(postgres_database.clone())?;
    assert_default_seed_names_are_preserved(&postgres_database)?;
    postgres_fixture.cleanup()?;

    Ok(())
}

#[test]
// 相同项目标识可存在于不同租户，所有读写都必须带完整租户作用域。
fn project_store_round_trips_info_with_full_tenant_isolation() -> Result<()> {
    for_each_project_store_provider(project_store_round_trip)?;
    Ok(())
}

#[test]
fn work_project_property_edits_preserve_other_fields_and_tenant_scope() -> Result<()> {
    use WorkProjectPropertyChange::{DueDate, Lead, Priority, StartDate, Status};

    for_each_project_store_provider(|store| {
        let tenant = TenantScope::new("platform-a", "company-a")?;
        let other_tenant = TenantScope::new("platform-a", "company-b")?;
        let id = "work-properties";
        let scope = project_scope(&tenant, id)?;
        let other_scope = project_scope(&other_tenant, id)?;
        let defaults = WorkProjectProperties::default();

        assert_eq!(store.work_properties(&scope)?, None);
        assert_eq!(
            store.update_work_properties(&scope, Status(WorkProjectStatus::Paused))?,
            None
        );
        store.create(&tenant, &full_info(id, "/workspace/a", "Project A"))?;
        store.create(&other_tenant, &full_info(id, "/workspace/b", "Project B"))?;
        assert_eq!(store.work_properties(&scope)?, Some(defaults.clone()));

        let start = "2026-12-04".parse()?;
        let due = "2026-12-07".parse()?;
        store.update_work_properties(&scope, Status(WorkProjectStatus::Paused))?;
        store.update_work_properties(&scope, Priority(WorkProjectPriority::High))?;
        store.update_work_properties(&scope, Lead(Some("Lead".into())))?;
        store.update_work_properties(&scope, StartDate(Some(start)))?;
        store.update_work_properties(&scope, DueDate(Some(due)))?;
        assert!(store.update_work_properties(&scope, DueDate(Some("2026-12-03".parse()?))).is_err());

        let expected = WorkProjectProperties {
            status: WorkProjectStatus::Paused,
            priority: WorkProjectPriority::High,
            lead: Some("Lead".into()),
            start_date: Some(start),
            due_date: Some(due),
        };
        assert_eq!(store.work_properties(&scope)?, Some(expected.clone()));
        store.update_work_properties(&scope, DueDate(None))?;
        store.update_work_properties(&scope, Lead(None))?;
        assert_eq!(
            store.work_properties(&scope)?,
            Some(WorkProjectProperties { lead: None, due_date: None, ..expected })
        );
        assert_eq!(store.work_properties(&other_scope)?, Some(defaults.clone()));

        assert!(store.delete(&scope)?);
        store.create(&tenant, &full_info(id, "/workspace/a", "Project A"))?;
        assert_eq!(store.work_properties(&scope)?, Some(defaults));
        Ok(())
    })
}

#[test]
fn project_initial_designation_is_saved_once_with_registration() -> Result<()> {
    for_each_project_store_provider(|store| {
        let tenant = TenantScope::default();
        let scope = project_scope(&tenant, "initial-project-properties")?;
        let project = full_info(scope.project_id().as_ref(), "/workspace/new", "New project");
        let chosen = WorkProjectProperties {
            lead: Some("member-1".into()),
            priority: WorkProjectPriority::High,
            start_date: Some("2026-12-04".parse()?),
            due_date: Some("2026-12-18".parse()?),
            ..Default::default()
        };
        store.create_with_work_properties(&scope, &project, &chosen)?;
        assert_eq!(store.get(&scope)?, Some(project.clone()));
        assert_eq!(store.work_properties(&scope)?, Some(chosen.clone()));

        let duplicate = store.create_with_work_properties(&scope, &project, &Default::default());
        assert!(duplicate.is_err());
        assert_eq!(store.work_properties(&scope)?, Some(chosen));
        Ok(())
    })
}

#[test]
fn project_access_is_owner_managed_and_filters_revoked_members() -> Result<()> {
    for_each_project_store_provider(|store| {
        let id = "restricted-project";
        let tenant = TenantScope::new("platform-a", "company-a")?;
        let owner = UserId::new("owner")?;
        let member = UserId::new("member")?;
        let outsider = UserId::new("outsider")?;
        let owned_tenant = tenant.clone().with_user_id(owner.clone());
        let owner_scope = project_scope(&owned_tenant, id)?;
        let member_scope = project_scope(&tenant.clone().with_user_id(member.clone()), id)?;
        let outsider_scope = project_scope(&tenant.clone().with_user_id(outsider), id)?;
        let anonymous_scope = project_scope(&tenant, id)?;
        store.create(&owned_tenant, &full_info(id, "/workspace/private", "Project"))?;
        let initial = store.project_access(&owner_scope)?.unwrap();
        assert_eq!(initial.owner.as_ref(), Some(&owner));
        assert_eq!(initial.visibility, ProjectVisibility::All);
        assert!(store.inaccessible_projects(&tenant)?.is_empty());

        let request = UpdateProjectAccessRequest {
            expected: initial.clone(),
            visibility: ProjectVisibility::Members,
            members: vec![member.clone(), owner],
        };
        for scope in [&member_scope, &outsider_scope, &anonymous_scope] {
            assert!(matches!(store.update_project_access(scope, request.clone())?, AccessUpdate::Forbidden));
        }
        let AccessUpdate::Saved(private) = store.update_project_access(&owner_scope, request.clone())? else {
            panic!("owner should be able to restrict access");
        };
        assert_eq!(private.members, vec![member]);
        assert!(!store.inaccessible_projects(owner_scope.tenant_scope())?.contains(id));
        assert!(!store.inaccessible_projects(member_scope.tenant_scope())?.contains(id));
        assert!(store.inaccessible_projects(outsider_scope.tenant_scope())?.contains(id));
        assert!(store.inaccessible_projects(&tenant)?.contains(id));
        assert!(matches!(store.update_project_access(&owner_scope, request.clone())?, AccessUpdate::Conflict));
        assert!(matches!(store.update_project_access(&outsider_scope, request)?, AccessUpdate::Missing));

        let revoke = UpdateProjectAccessRequest {
            expected: private,
            visibility: ProjectVisibility::Members,
            members: Vec::new(),
        };
        assert!(matches!(store.update_project_access(&owner_scope, revoke)?, AccessUpdate::Saved(_)));
        assert!(store.inaccessible_projects(member_scope.tenant_scope())?.contains(id));
        let other = TenantScope::new("platform-a", "company-b")?;
        store.create(&other, &full_info(id, "/workspace/other", "Other project"))?;
        assert!(store.inaccessible_projects(&other)?.is_empty());
        Ok(())
    })
}

fn project_store_round_trip(store: &ProjectStore) -> Result<()> {
    let tenant_a = TenantScope::new("platform-a", "company-a")?;
    let tenant_b = TenantScope::new("platform-b", "company-b")?;
    let scope_a = project_scope(&tenant_a, "same-project")?;
    let scope_b = project_scope(&tenant_b, "same-project")?;
    let project_a = full_info("same-project", "/workspace/a", "Tenant A");
    let mut project_b = full_info("same-project", "/workspace/b", "Tenant B");

    store.create(&tenant_a, &project_a)?;
    store.create(&tenant_b, &project_b)?;

    assert_eq!(store.get(&scope_a)?, Some(project_a.clone()));
    assert_eq!(store.get(&scope_b)?, Some(project_b.clone()));
    assert_eq!(store.list(&tenant_a)?, vec![project_a.clone()]);
    assert_eq!(store.list(&tenant_b)?, vec![project_b.clone()]);

    project_b.name = Some("Tenant B updated".to_owned());
    project_b.time.updated = 30;
    assert!(store.update(&scope_b, &project_b)?);
    assert_eq!(store.get(&scope_a)?, Some(project_a.clone()));
    assert_eq!(store.get(&scope_b)?, Some(project_b.clone()));

    assert!(store.add_sandbox(&scope_b, "/workspace/b-sandbox-2")?);
    assert!(store.remove_sandbox(&scope_b, "/workspace/b-sandbox")?);
    assert_eq!(
        store.get(&scope_b)?.expect("tenant B project should exist").sandboxes,
        vec!["/workspace/b-sandbox-2".to_owned()]
    );
    assert_eq!(
        store.get(&scope_a)?.expect("tenant A project should exist").sandboxes,
        vec!["/workspace/a-sandbox".to_owned()]
    );

    assert!(store.delete(&scope_b)?);
    assert_eq!(store.get(&scope_b)?, None);
    assert_eq!(store.get(&scope_a)?, Some(project_a));

    Ok(())
}

#[test]
fn task_prefix_is_write_once_and_unique_within_a_tenant() -> Result<()> {
    for_each_project_store_provider(|store| {
        let tenant = TenantScope::default();
        let other_tenant = TenantScope::new("prefix-platform", "prefix-company")?;
        let first = project_scope(&tenant, "prefix-first")?;
        let second = project_scope(&tenant, "prefix-second")?;
        let other = project_scope(&other_tenant, "prefix-first")?;
        let first_dir = tempfile::tempdir()?;
        let second_dir = tempfile::tempdir()?;
        let other_dir = tempfile::tempdir()?;
        for (scope, directory, name) in [
            (&first, first_dir.path(), "First"),
            (&second, second_dir.path(), "Second"),
            (&other, other_dir.path(), "Other"),
        ] {
            store.create(scope.tenant_scope(), &full_info(
                scope.project_id().as_ref(),
                &directory.to_string_lossy(),
                name,
            ))?;
        }

        assert_eq!(store.task_prefix(&first)?, None);
        assert_eq!(store.next_task_number_for_directory(&tenant, first_dir.path())?, "ISSUE-1");
        let prefix = "DHB-1_2.3";
        store.mutate_with_task_prefix(&first, Some(prefix), |_| {})?;
        assert_eq!(store.task_prefix(&first)?.as_deref(), Some(prefix));
        store.mutate_with_task_prefix(&first, Some(prefix), |_| {})?;
        for invalid in ["", "TRACK"] {
            assert!(store.mutate_with_task_prefix(&first, Some(invalid), |_| {}).is_err());
        }
        for invalid in [
            prefix, "ISSUE", "track", "TRaCK", "1TRACK", "-TRACK", "_TRACK", ".TRACK", "TRACK-",
            "TRACK_", "TRACK.", " TRACK", "TRACK ", "TR ACK", "TR/ACK", "TR任ACK",
        ] {
            assert!(store.mutate_with_task_prefix(&second, Some(invalid), |project| {
                project.name = None;
            }).is_err());
        }
        assert_eq!(store.task_prefix(&second)?, None);
        assert_eq!(store.get(&second)?.unwrap().name.as_deref(), Some("Second"));
        assert_eq!(store.next_task_number_for_directory(&tenant, first_dir.path())?, "DHB-1_2.3-1");
        assert_eq!(store.next_task_number_for_directory(&tenant, second_dir.path())?, "ISSUE-2");
        assert_eq!(store.next_task_number_for_directory(&tenant, first_dir.path())?, "DHB-1_2.3-2");
        store.mutate_with_task_prefix(&second, Some("A"), |_| {})?;
        assert_eq!(store.next_task_number_for_directory(&tenant, second_dir.path())?, "A-1");

        store.mutate_with_task_prefix(&other, Some(prefix), |_| {})?;
        assert_eq!(store.task_prefix(&other)?.as_deref(), Some(prefix));
        assert_eq!(
            store.next_task_number_for_directory(&other_tenant, other_dir.path())?,
            "DHB-1_2.3-1"
        );
        Ok(())
    })
}

#[test]
fn project_store_import_and_mutate_roll_back_on_conflict() -> Result<()> {
    for_each_project_store_provider(project_store_transaction_rollbacks)?;
    Ok(())
}

fn project_store_transaction_rollbacks(store: &ProjectStore) -> Result<()> {
    let tenant = TenantScope::new("rollback-platform", "rollback-company")?;
    let existing = full_info("existing", "/workspace/existing", "Existing");
    store.create(&tenant, &existing)?;

    let inserted_before_conflict = full_info("inserted", "/workspace/inserted", "Inserted");
    let conflicting = full_info("existing", "/workspace/conflict", "Conflict");
    let error = store
        .import_exact_registry(&tenant, &[inserted_before_conflict.clone(), conflicting])
        .expect_err("registry conflict must roll back the transaction");
    assert!(error.to_string().contains("project registry conflict"));
    assert_eq!(store.get(&project_scope(&tenant, "inserted")?)?, None);
    assert_eq!(store.get(&project_scope(&tenant, "existing")?)?, Some(existing.clone()));

    let existing_scope = project_scope(&tenant, "existing")?;
    let error = store
        .mutate(&existing_scope, |project| project.worktree = " ".to_owned())
        .expect_err("invalid mutation must roll back the transaction");
    assert!(error.to_string().contains("project worktree must not be empty"));
    assert_eq!(store.get(&existing_scope)?, Some(existing));
    Ok(())
}

#[test]
fn project_store_rejects_blank_scope_and_preserves_same_id_across_tenants() -> Result<()> {
    assert!(TenantScope::new(" ", "company").is_err());
    assert!(TenantScope::new("platform", "\t").is_err());
    assert!(ProjectScope::new(TenantScope::default(), ProjectId::from(" ")).is_err());

    let temp_dir = tempfile::tempdir()?;
    let store = ProjectStore::new(GlobalDatabase::new(temp_dir.path().join("db.sqlite3"))?)?;
    let tenant_a = TenantScope::new("platform", "company-a")?;
    let tenant_b = TenantScope::new("platform", "company-b")?;

    let mut blank_id = full_info(" ", "/workspace/a", "Blank ID");
    assert!(store.create(&tenant_a, &blank_id).is_err());
    blank_id.id = "same-project".to_owned();
    blank_id.worktree = " \t".to_owned();
    assert!(store.create(&tenant_a, &blank_id).is_err());

    let project_a = full_info("same-project", "/workspace/a", "Tenant A");
    let project_b = full_info("same-project", "/workspace/b", "Tenant B");
    store.create(&tenant_a, &project_a)?;
    store.create(&tenant_b, &project_b)?;

    let missing_scope = project_scope(&tenant_a, "missing")?;
    assert_eq!(store.get(&missing_scope)?, None);
    assert!(!store.update(&missing_scope, &full_info("missing", "/missing", "Missing"))?);
    assert!(!store.delete(&missing_scope)?);
    assert!(!store.add_sandbox(&missing_scope, "/missing-sandbox")?);
    assert!(!store.remove_sandbox(&missing_scope, "/missing-sandbox")?);

    let tenant_a_scope = project_scope(&tenant_a, "same-project")?;
    let mismatched_info = full_info("other-project", "/workspace/other", "Other");
    assert!(store.update(&tenant_a_scope, &mismatched_info).is_err());
    assert_eq!(store.get(&tenant_a_scope)?, Some(project_a));
    assert_eq!(store.get(&project_scope(&tenant_b, "same-project")?)?, Some(project_b));

    Ok(())
}

#[test]
fn project_store_rejects_duplicate_registry_ids_before_writing() -> Result<()> {
    let temp_dir = tempfile::tempdir()?;
    let store = ProjectStore::new(GlobalDatabase::new(temp_dir.path().join("db.sqlite3"))?)?;
    let tenant = TenantScope::new("duplicate-platform", "duplicate-company")?;
    let first = full_info("duplicate", "/workspace/first", "First");
    let second = full_info("duplicate", "/workspace/second", "Second");

    let error = store
        .import_exact_registry(&tenant, &[first, second])
        .expect_err("duplicate source ids must be rejected before import");

    assert!(error.to_string().contains("duplicate project id in registry import"));
    assert!(store.list(&tenant)?.is_empty());
    Ok(())
}

#[test]
fn project_store_rejects_inexact_empty_registry_import() -> Result<()> {
    let temp_dir = tempfile::tempdir()?;
    let store = ProjectStore::new(GlobalDatabase::new(temp_dir.path().join("db.sqlite3"))?)?;
    let tenant = TenantScope::new("exact-platform", "exact-company")?;
    let existing = full_info("existing", "/workspace/existing", "Existing");
    store.create(&tenant, &existing)?;

    let error = store
        .import_exact_registry(&tenant, &[])
        .expect_err("an exact empty import must reject an existing target row");

    assert!(error.to_string().contains("count verification failed"));
    assert_eq!(store.list(&tenant)?, vec![existing]);
    Ok(())
}

#[test]
fn project_store_conversion_helpers_cover_invalid_boundaries() {
    assert_eq!(super::serialize_vcs(None), None);
    assert_eq!(super::serialize_vcs(Some(&Vcs::Git)), Some("git"));
    assert_eq!(super::parse_vcs("git").expect("git should be supported"), Vcs::Git);
    assert!(
        super::parse_vcs("svn").expect_err("unsupported vcs must fail").to_string().contains("svn")
    );

    assert_eq!(super::to_sql_timestamp(i64::MAX as u64).expect("i64 max should fit"), i64::MAX);
    assert!(super::to_sql_timestamp(i64::MAX as u64 + 1).is_err());
    assert_eq!(super::from_sql_timestamp(0).expect("zero should convert"), 0);
    assert!(super::from_sql_timestamp(-1).is_err());
}

fn project_scope(tenant: &TenantScope, project_id: &str) -> Result<ProjectScope> {
    Ok(ProjectScope::new(tenant.clone(), ProjectId::from(project_id))?)
}

fn full_info(id: &str, worktree: &str, name: &str) -> Info {
    Info {
        id: id.to_owned(),
        worktree: worktree.to_owned(),
        vcs: Some(Vcs::Git),
        name: Some(name.to_owned()),
        icon: Some(Icon {
            url: Some(format!("https://example.test/{id}.png")),
            override_icon: Some("rocket".to_owned()),
            color: Some("#123456".to_owned()),
        }),
        commands: Some(Commands { start: Some("cargo run".to_owned()) }),
        time: TimeInfo { created: 10, updated: 20, initialized: Some(15) },
        sandboxes: vec![format!("{worktree}-sandbox")],
    }
}

fn assert_sqlite_object_exists(
    connection: &Connection,
    object_type: &str,
    name: &str,
) -> Result<()> {
    let count: i64 = connection.query_row(
        "SELECT COUNT(*) FROM sqlite_master WHERE type = ?1 AND name = ?2",
        (object_type, name),
        |row| row.get(0),
    )?;
    assert_eq!(count, 1, "missing sqlite {object_type}: {name}");
    Ok(())
}

fn project_columns(connection: &Connection) -> Result<Vec<String>> {
    let mut statement = connection.prepare("PRAGMA table_info(projects)")?;
    let columns =
        statement.query_map([], |row| row.get(1))?.collect::<rusqlite::Result<Vec<String>>>()?;
    Ok(columns)
}

fn expected_seed_catalog() -> SeedCatalog {
    SeedCatalog {
        platforms: vec![
            ("10000".to_owned(), "默认平台".to_owned()),
            ("10001".to_owned(), "测试平台1".to_owned()),
            ("10002".to_owned(), "测试平台2".to_owned()),
        ],
        companies: vec![
            ("10000".to_owned(), "100000000".to_owned(), "默认公司".to_owned()),
            ("10000".to_owned(), "100000001".to_owned(), "测试公司1".to_owned()),
            ("10000".to_owned(), "100000002".to_owned(), "测试公司2".to_owned()),
            ("10000".to_owned(), "100000003".to_owned(), "测试公司3".to_owned()),
            ("10000".to_owned(), "100000004".to_owned(), "测试公司4".to_owned()),
            ("10000".to_owned(), "100000005".to_owned(), "测试公司5".to_owned()),
            ("10001".to_owned(), "100010000".to_owned(), "默认公司".to_owned()),
            ("10001".to_owned(), "100010001".to_owned(), "测试公司1".to_owned()),
            ("10001".to_owned(), "100010002".to_owned(), "测试公司2".to_owned()),
            ("10001".to_owned(), "100010003".to_owned(), "测试公司3".to_owned()),
            ("10001".to_owned(), "100010004".to_owned(), "测试公司4".to_owned()),
            ("10001".to_owned(), "100010005".to_owned(), "测试公司5".to_owned()),
            ("10002".to_owned(), "100020000".to_owned(), "默认公司".to_owned()),
            ("10002".to_owned(), "100020001".to_owned(), "测试公司1".to_owned()),
            ("10002".to_owned(), "100020002".to_owned(), "测试公司2".to_owned()),
            ("10002".to_owned(), "100020003".to_owned(), "测试公司3".to_owned()),
            ("10002".to_owned(), "100020004".to_owned(), "测试公司4".to_owned()),
            ("10002".to_owned(), "100020005".to_owned(), "测试公司5".to_owned()),
        ],
    }
}

fn load_seed_catalog(database: &GlobalDatabase) -> Result<SeedCatalog> {
    match database.provider() {
        DatabaseProvider::Sqlite => {
            let connection = database.connect_sqlite()?;
            let platforms = connection
                .prepare("SELECT platform_id, name FROM platform ORDER BY platform_id")?
                .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            let companies = connection
                .prepare(
                    "SELECT platform_id, company_id, name
                     FROM company
                     ORDER BY platform_id, company_id",
                )?
                .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            Ok(SeedCatalog { platforms, companies })
        }
        DatabaseProvider::Postgres => {
            let mut connection = database.connect_postgres()?;
            let platforms = connection
                .query("SELECT platform_id, name FROM platform ORDER BY platform_id", &[])?
                .into_iter()
                .map(|row| (row.get(0), row.get(1)))
                .collect();
            let companies = connection
                .query(
                    "SELECT platform_id, company_id, name
                     FROM company
                     ORDER BY platform_id, company_id",
                    &[],
                )?
                .into_iter()
                .map(|row| (row.get(0), row.get(1), row.get(2)))
                .collect();
            Ok(SeedCatalog { platforms, companies })
        }
    }
}

fn rename_default_seed_entries(database: &GlobalDatabase) -> Result<()> {
    match database.provider() {
        DatabaseProvider::Sqlite => {
            let connection = database.connect_sqlite()?;
            connection.execute(
                "UPDATE platform SET name = '自定义平台' WHERE platform_id = ?1",
                [DEFAULT_PLATFORM_ID],
            )?;
            connection.execute(
                "UPDATE company SET name = '自定义公司'
                 WHERE platform_id = ?1 AND company_id = ?2",
                [DEFAULT_PLATFORM_ID, DEFAULT_COMPANY_ID],
            )?;
        }
        DatabaseProvider::Postgres => {
            let mut connection = database.connect_postgres()?;
            connection.execute(
                "UPDATE platform SET name = '自定义平台' WHERE platform_id = $1",
                &[&DEFAULT_PLATFORM_ID],
            )?;
            connection.execute(
                "UPDATE company SET name = '自定义公司'
                 WHERE platform_id = $1 AND company_id = $2",
                &[&DEFAULT_PLATFORM_ID, &DEFAULT_COMPANY_ID],
            )?;
        }
    }
    Ok(())
}

fn assert_default_seed_names_are_preserved(database: &GlobalDatabase) -> Result<()> {
    let catalog = load_seed_catalog(database)?;
    assert_eq!(catalog.platforms.len(), 3);
    assert_eq!(catalog.companies.len(), 18);
    assert_eq!(catalog.platforms[0], ("10000".to_owned(), "自定义平台".to_owned()));
    assert_eq!(
        catalog.companies[0],
        ("10000".to_owned(), "100000000".to_owned(), "自定义公司".to_owned())
    );
    Ok(())
}

// 同一行为集复用于 SQLite 与 PostgreSQL，确保后端契约一致。
fn for_each_project_store_provider(
    mut check: impl FnMut(&ProjectStore) -> Result<()>,
) -> Result<()> {
    let sqlite_home = tempfile::tempdir()?;
    let sqlite_database_path = sqlite_home.path().join("global").join("_index.sqlite3");
    let sqlite_store = ProjectStore::new(GlobalDatabase::new(&sqlite_database_path)?)?;
    check(&sqlite_store)?;

    let postgres_fixture = agent_database::test_support::postgres_test_database!();
    let postgres_store = ProjectStore::new(postgres_fixture.database().clone())?;
    check(&postgres_store)?;
    postgres_fixture.cleanup()?;
    Ok(())
}
