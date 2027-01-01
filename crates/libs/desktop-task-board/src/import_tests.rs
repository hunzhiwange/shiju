use super::*;
use config_ui::DesktopLocale;
use desktop_task_model::TaskType;
use vw_api_agent_scheduler::TASK_BOARD_CREATE_DETAILS_METADATA_KEY as DETAILS;

#[test]
fn examples_round_trip_presets_and_custom_fields_in_each_format() {
    let settings = TaskBoardSettings::new();
    let catalog = Catalog { settings: Some(&settings), ..Default::default() };
    for locale in [
        DesktopLocale::SimplifiedChinese,
        DesktopLocale::TraditionalChinese,
        DesktopLocale::English,
    ] {
        let i18n = I18n::new(locale);
        for format in [ImportFormat::Json, ImportFormat::Csv, ImportFormat::Tsv] {
            let mut state = ImportState { format, ..Default::default() };
            for preset in [ExampleAction::Common, ExampleAction::All, ExampleAction::Minimal] {
                assert!(!state.update_example(preset.clone(), false));
                let example = state.example(catalog, i18n);
                let requests = requests(&example, catalog, i18n).unwrap();
                assert_eq!(requests.len(), 2);
                let kinds = if matches!(preset, ExampleAction::Minimal) {
                    ["task", "task"]
                } else {
                    ["production_bug", "testing"]
                };
                for (request, kind) in requests.iter().zip(kinds) {
                    assert_eq!(request.metadata[DETAILS]["task_type"], kind);
                    assert!(!request.metadata["prompt"].as_str().unwrap().is_empty());
                }
                let pending = desktop_task_model::remaining_import(&example, 1).unwrap();
                assert_eq!(tasks_from_import_content(&pending, catalog, i18n).unwrap().len(), 1);
            }
            assert!(!state.update_example(ExampleAction::Insert, false));
            assert!(state.update_example(ExampleAction::Insert, true));
            state.generated = true;
            assert!(!state.update_example(ExampleAction::Toggle("prompt", false), false));
            assert!(state.update_example(ExampleAction::Toggle("title", true), false));
            assert!(state.update_example(ExampleAction::Toggle("prompt", false), false));
            let example = state.example(catalog, i18n);
            assert!(!example.contains("prompt"));
            let task = tasks_from_import_content(&example, catalog, i18n).unwrap().remove(0);
            assert_eq!(task.task_type, TaskType::Task);
            assert_eq!(task.prompt, task.description);
        }
    }
}

#[test]
fn import_requests_keep_per_row_details_and_resolve_catalog_names() {
    let settings = TaskBoardSettings::new();
    let i18n = I18n::new(DesktopLocale::English);
    let labels = [Label {
        id: "label-1".into(),
        name: "UI".into(),
        color: "#FF0000".into(),
        description: String::new(),
        archived: false,
    }];
    let catalog = Catalog { settings: Some(&settings), labels: &labels, ..Default::default() };
    let input = r##"[
        {"title":"login","task_type":"需求","priority":17,"prompt":"fix it","title_color":"#010203",
        "start_date":"2026-01-01","due_date":"2026-01-02","assignee":"Lee","labels":["UI","label-1"],
        "properties":{"notes":{"type":"text","value":"checked"}},"archived":true,"resolution":"resolved"},
        {"prompt":"another task"}
    ]"##;
    let batch = requests(input, catalog, i18n).unwrap();
    assert_eq!(batch[0].title, "login");
    let metadata = &batch[0].metadata;
    assert_eq!(metadata["prompt"], "fix it");
    assert_eq!(metadata["priority"], 17);
    assert_eq!(metadata["assignee"], "Lee");
    assert_eq!(metadata[TASK_LABEL_IDS_METADATA_KEY], json!(["label-1"]));
    assert_eq!(metadata[DETAILS]["task_type"], "requirement");
    assert_eq!(metadata[DETAILS]["title_color"], json!([1, 2, 3]));
    assert_eq!(metadata[DETAILS]["due_date"], "2026-01-02");
    assert_eq!(metadata[DETAILS]["properties"]["notes"]["value"], "checked");
    assert_eq!(metadata[DETAILS]["archived"], true);
    assert_eq!(metadata[DETAILS]["resolution"], "resolved");
    assert_eq!(batch[1].metadata[DETAILS]["task_type"], "task");
    assert_eq!(batch[1].metadata["priority"], settings.default_priority);
    assert!(batch[1].metadata.get(TASK_LABEL_IDS_METADATA_KEY).is_none());
    assert!(batch[1].metadata[DETAILS].get("archived").is_none());
    assert!(batch[1].generate_task_id);
}

#[test]
fn validation_finds_invalid_items_before_any_gateway_calls() {
    let settings = TaskBoardSettings::new();
    let catalog = Catalog { settings: Some(&settings), ..Default::default() };
    let i18n = I18n::new(DesktopLocale::English);
    for input in [
        "title,start_date,due_date\nfirst,,\nsecond,2026-02-02,2026-02-01",
        "prompt,status\nfirst,\nsecond,missing",
        "title,label_ids\nfirst,\nsecond,missing",
        r#"[{"title":"first"},{}]"#,
    ] {
        assert!(requests(input, catalog, i18n).unwrap_err().contains("Item 2"));
    }
    assert!(requests("[]", catalog, i18n).is_err());
}

fn option(id: &str, name: &str) -> Label {
    Label {
        id: id.into(),
        name: name.into(),
        color: "#123456".into(),
        description: String::new(),
        archived: false,
    }
}

#[test]
fn import_defaults_fill_only_missing_values_in_json_csv_and_tsv() {
    let settings = TaskBoardSettings::new();
    let i18n = I18n::new(DesktopLocale::SimplifiedChinese);
    let labels = [option("a", "待办"), option("b", "紧急")];
    let modules = [Module { definition: option("auth", "认证"), owner: None }];
    let mut state = ImportState::default();
    for (key, id) in [("module_ids", "auth"), ("label_ids", "a"), ("label_ids", "b")] {
        assert!(state.fields.contains(&key));
        assert!(!state.update_example(ExampleAction::SetDefault(key, id.into(), true), false));
    }
    assert!(state.preview);
    let catalog = Catalog {
        settings: Some(&settings),
        labels: &labels,
        modules: &modules,
        defaults: Some(&state.defaults),
        ..Default::default()
    };
    for input in [
        r#"[{"title":"one"},{"title":"two","label_ids":["紧急"],"module_ids":[]},{"title":"three","label_ids":[],"module_ids":["auth"]}]"#,
        "title,label_ids,module_ids\none,,\ntwo,b,[]\nthree,[],auth",
        "title\tlabel_ids\tmodule_ids\none\t\t\ntwo\tb\t[]\nthree\t[]\tauth",
    ] {
        let rows = requests(input, catalog, i18n).unwrap();
        assert_eq!(rows[0].metadata[TASK_LABEL_IDS_METADATA_KEY], json!(["a", "b"]));
        assert_eq!(rows[0].metadata[TASK_MODULE_IDS_METADATA_KEY], json!(["auth"]));
        assert_eq!(rows[1].metadata[TASK_LABEL_IDS_METADATA_KEY], json!(["b"]));
        assert!(rows[1].metadata.get(TASK_MODULE_IDS_METADATA_KEY).is_none());
        assert!(rows[2].metadata.get(TASK_LABEL_IDS_METADATA_KEY).is_none());
    }
    for format in [ImportFormat::Json, ImportFormat::Csv, ImportFormat::Tsv] {
        let sample = state.example_for(format, catalog, i18n);
        let without_defaults = Catalog { defaults: None, ..catalog };
        for task in tasks_from_import_content(&sample, without_defaults, i18n).unwrap() {
            assert_eq!(task.label_ids, ["a", "b"]);
            assert_eq!(task.module_ids, ["auth"]);
        }
    }
    state.update_example(ExampleAction::Toggle("label_ids", false), false);
    assert!(!state.defaults.values.contains_key("label_ids"));
    state.update_example(ExampleAction::Minimal, false);
    assert!(state.defaults.values.is_empty());
}

#[test]
fn field_help_and_ai_prompt_share_project_ids_but_not_editor_or_assignee_data() {
    let settings = TaskBoardSettings::new();
    let i18n = I18n::new(DesktopLocale::SimplifiedChinese);
    let labels = [option("tag-7", "回归"), Label { archived: true, ..option("old-tag", "禁用") }];
    let modules = [Module { definition: option("mod-9", "控制台"), owner: None }];
    let tasks = [Task {
        assignee: "private-name".into(),
        prompt: "private-content".into(),
        ..Task::default()
    }];
    let catalog = Catalog {
        settings: Some(&settings),
        labels: &labels,
        modules: &modules,
        tasks: &tasks,
        ..Default::default()
    };
    let mut state = ImportState { format: ImportFormat::Tsv, ..Default::default() };
    state.update_example(ExampleAction::SetDefault("module_ids", "mod-9".into(), true), false);
    let prompt = state.ai_prompt(catalog, i18n);
    for (field, mapping) in [
        ("task_type", "需求 → requirement"),
        ("label_ids", "回归 → tag-7"),
        ("module_ids", "控制台 → mod-9"),
    ] {
        assert!(catalog.help(field, i18n).contains(mapping));
        assert!(prompt.contains(mapping));
    }
    assert!(catalog.help("assignee", i18n).contains("private-name"));
    assert!(catalog.help("resolution", i18n).contains("未解决 → unresolved"));
    assert!(!prompt.contains("old-tag") && !prompt.contains("private-"));
    let example = prompt.rsplit_once("\n\n").unwrap().1;
    assert!(example.starts_with('['));
    let requests = requests(example, catalog, i18n).unwrap();
    assert_eq!(requests[0].metadata[TASK_MODULE_IDS_METADATA_KEY], json!(["mod-9"]));
    state.update_example(ExampleAction::Minimal, false);
    assert!(!state.ai_prompt(catalog, i18n).contains("mod-9"));
}

#[test]
fn property_examples_show_importable_option_ids_and_ignore_archived_options() {
    use vw_api_agent_scheduler::AgentSchedulerTaskPropertyOption;
    let settings = TaskBoardSettings::new();
    let i18n = I18n::new(DesktopLocale::SimplifiedChinese);
    let properties = [Property {
        id: "p-1".into(),
        name: "地区".into(),
        kind: Kind::SingleSelect,
        icon: Default::default(),
        description: String::new(),
        archived: false,
        options: vec![
            AgentSchedulerTaskPropertyOption {
                id: "west".into(),
                name: "西区".into(),
                color: None,
                archived: true,
            },
            AgentSchedulerTaskPropertyOption {
                id: "east".into(),
                name: "东区".into(),
                color: None,
                archived: false,
            },
        ],
    }];
    let catalog =
        Catalog { settings: Some(&settings), properties: &properties, ..Default::default() };
    let guide = catalog.help("properties", i18n);
    assert!(
        guide.contains("地区 → p-1") && guide.contains("东区 → east") && !guide.contains("west")
    );
    let mut state = ImportState::default();
    state.update_example(ExampleAction::Toggle("properties", true), true);
    for format in [ImportFormat::Json, ImportFormat::Csv, ImportFormat::Tsv] {
        let sample = state.example_for(format, catalog, i18n);
        let requests = requests(&sample, catalog, i18n).unwrap();
        assert_eq!(
            requests[0].metadata[DETAILS]["properties"]["p-1"],
            json!({"type":"single_select","value":"east"})
        );
    }
}

#[test]
fn scalar_choices_drive_examples_and_fill_only_missing_fields() {
    let settings = TaskBoardSettings::new();
    let i18n = I18n::new(DesktopLocale::SimplifiedChinese);
    let mut state = ImportState::default();
    state.update_example(ExampleAction::All, true);
    for (key, value) in [
        ("task_type", "requirement"),
        ("task_type", "story"),
        ("task_type", "backend"),
        ("priority", "250"),
        ("assignee", "Lee"),
        ("resolution", "resolved"),
        ("archived", "true"),
        ("title_color", "#AABBCC"),
        ("start_date", "2030-04-01"),
        ("due_date", "2030-04-03"),
        ("title", "名称"),
        ("prompt", "说明"),
    ] {
        state.update_example(ExampleAction::SetDefault(key, value.into(), true), true);
    }
    let catalog = Catalog {
        settings: Some(&settings),
        defaults: Some(&state.defaults),
        ..Default::default()
    };
    let prompt = state.ai_prompt(catalog, i18n);
    assert!(prompt.contains(r#"["requirement","story","backend"]"#));
    assert!(prompt.contains("未另行指定时使用 250"));
    for format in [ImportFormat::Json, ImportFormat::Csv, ImportFormat::Tsv] {
        let demo = state.example_for(format, catalog, i18n);
        let rows =
            tasks_from_import_content(&demo, Catalog { defaults: None, ..catalog }, i18n).unwrap();
        assert_eq!(
            rows.iter().map(|r| r.task_type).collect::<Vec<_>>(),
            [TaskType::Requirement, TaskType::Story, TaskType::Backend]
        );
        assert!(
            rows.iter()
                .all(|r| r.priority == 250 && r.archived && r.title_color == Some([170, 187, 204]))
        );
    }
    for raw in [
        r#"[{"title":"first"},{"title":"second","task_type":"design","priority":8,"archived":false,"assignee":"Pat","prompt":"custom"}]"#,
        "title,task_type,priority,archived,assignee,prompt\nfirst,,,,,\nsecond,design,8,false,Pat,custom",
        "任务名称\t任务类型\t优先级\t已归档\t负责人\t任务需求\nfirst\nsecond\tdesign\t8\tfalse\tPat\tcustom",
    ] {
        let rows = tasks_from_import_content(raw, catalog, i18n).unwrap();
        assert_eq!(rows[0].task_type, TaskType::Task);
        assert_eq!(rows[0].description, "first");
        assert_eq!(rows[0].prompt, "说明");
        assert_eq!(rows[0].priority, 250);
        assert!(rows[0].archived);
        assert_eq!(rows[1].task_type, TaskType::Design);
        assert_eq!(rows[1].assignee, "Pat");
        assert_eq!(rows[1].prompt, "custom");
        assert_eq!(rows[1].priority, 8);
        assert!(!rows[1].archived);
    }
    assert!(requests("[{}]", catalog, i18n).is_err());
}

#[test]
fn project_property_choices_keep_types_and_respect_empty_objects() {
    let settings = TaskBoardSettings::new();
    let i18n = I18n::new(DesktopLocale::English);
    let properties:Vec<Property>=serde_json::from_value(json!([
        {"name":"Tags","id":"tags","kind":"multi_select","options":[
            {"name":"A","id":"a"},{"name":"B","id":"b"},{"name":"Hidden","id":"c","archived":true}]},
        {"name":"Enabled","id":"flag","kind":"checkbox"},
        {"name":"Count","id":"count","kind":"number"}
    ])).unwrap();
    let mut state = ImportState::default();
    state.update_example(ExampleAction::Toggle("properties", true), true);
    let catalog =
        Catalog { settings: Some(&settings), properties: &properties, ..Default::default() };
    for (key, value) in [("tags", "a"), ("tags", "b"), ("flag", "false"), ("count", "12")] {
        state.update_example(ExampleAction::Property(Some(key.into())), true);
        let choices = catalog.choices(&state, "properties", i18n);
        assert!(!choices.options.iter().any(|(_, id)| id == "c"));
        state.update_example(choices.toggle(value, true), true);
    }
    let catalog = Catalog { defaults: Some(&state.defaults), ..catalog };
    let expected = json!({
        "tags":{"type":"multi_select","value":["a","b"]},
        "flag":{"type":"checkbox","value":false},
        "count":{"type":"number","value":"12"}
    });
    let sample: Value = serde_json::from_str(&state.example(catalog, i18n)).unwrap();
    assert_eq!(sample[0]["properties"], expected);
    let rows = requests(r#"[{"title":"a"},{"title":"b","properties":{}}]"#, catalog, i18n).unwrap();
    assert_eq!(rows[0].metadata[DETAILS]["properties"], expected);
    assert!(rows[1].metadata[DETAILS].get("properties").is_none());
}

#[test]
fn custom_choices_validate_input_and_multiple_choices_do_not_pick_an_arbitrary_default() {
    let settings = TaskBoardSettings::new();
    let i18n = I18n::new(DesktopLocale::English);
    let catalog = Catalog { settings: Some(&settings), ..Default::default() };
    let mut state = ImportState::default();
    for (key, input, expected) in [
        ("priority", "0", None),
        ("priority", "007", Some("7")),
        ("title_color", "aabbcc", Some("#AABBCC")),
        ("title_color", "#GGGGGG", None),
        ("start_date", "2026-02-29", None),
        ("scheduled_at", "2000-01-01 12:00", None),
        ("assignee", "  Alex  ", Some("Alex")),
    ] {
        assert_eq!(catalog.choices(&state, key, i18n).custom_value(input).as_deref(), expected);
    }
    for (key, value) in [
        ("priority", "100"),
        ("priority", "750"),
        ("start_date", "2030-06-02"),
        ("due_date", "2030-06-01"),
    ] {
        state.update_example(ExampleAction::SetDefault(key, value.into(), true), true);
    }
    assert!(state.example_error(catalog, i18n).is_some());
    state.update_example(ExampleAction::ClearDefaults("start_date"), true);
    assert!(state.example_error(catalog, i18n).is_none());
    let catalog = Catalog { defaults: Some(&state.defaults), ..catalog };
    let rows = tasks_from_import_content("title\nexample", catalog, i18n).unwrap();
    assert_eq!(rows[0].priority, settings.default_priority);
}
