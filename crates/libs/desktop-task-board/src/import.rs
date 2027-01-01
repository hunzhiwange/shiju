use chrono::{Days, Local, NaiveDate};
use desktop_i18n::I18n;
use desktop_task_model::{IMPORT_FIELDS, ImportFormat, TaskBoardSettings};
use desktop_task_model::{Task, TaskImportRecord, TaskResolution, import_item_error};
use serde_json::{Value, json};
use vw_api_agent_scheduler::{
    AgentSchedulerCreateTaskRequest, AgentSchedulerTaskBoardCreateDetailsDto,
    TASK_LABEL_IDS_METADATA_KEY, TASK_MODULE_IDS_METADATA_KEY,
};
use vw_api_agent_scheduler::{
    AgentSchedulerTaskLabelDto as Label, AgentSchedulerTaskModuleDto as Module,
    AgentSchedulerTaskPropertyDto as Property, AgentSchedulerTaskPropertyKind as Kind,
    AgentSchedulerTaskReleaseDto as Release,
};

use std::collections::BTreeMap;

mod choices;
mod guide;
pub(crate) use choices::Choices;
use vw_api_agent_scheduler::{
    AgentSchedulerTaskPropertyValue as PropertyValue, AgentSchedulerTaskPropertyValues,
};

#[derive(Debug, Default)]
pub struct ImportDefaults {
    pub values: BTreeMap<&'static str, Vec<String>>,
    pub properties: AgentSchedulerTaskPropertyValues,
}

impl ImportDefaults {
    pub fn selected(&self, key: &str) -> &[String] {
        self.values.get(key).map(Vec::as_slice).unwrap_or_default()
    }

    pub fn count(&self, key: &str) -> usize {
        if key == "properties" { self.properties.len() } else { self.selected(key).len() }
    }

    // A scalar with multiple choices is an example set, never an arbitrary fallback.
    fn for_import(&self) -> serde_json::Map<String, Value> {
        let mut fields = serde_json::Map::new();
        for (&key, values) in &self.values {
            if key != "task_type"
                && (key.ends_with("_ids") || values.len() == 1)
                && let Some(value) = self.example_value(key, 0)
            {
                fields.insert(key.to_owned(), value);
            }
        }
        if !self.properties.is_empty() {
            fields.insert("properties".into(), json!(self.properties));
        }
        fields
    }

    pub fn example_value(&self, key: &str, index: usize) -> Option<Value> {
        if key == "properties" {
            return (!self.properties.is_empty()).then(|| json!(self.properties));
        }
        let values = self.selected(key);
        if values.is_empty() {
            return None;
        }
        let value = &values[index % values.len()];
        Some(match key {
            "priority" => json!(value.parse::<u32>().ok()?),
            "archived" => json!(value.parse::<bool>().ok()?),
            _ if key.ends_with("_ids") => json!(values),
            _ => json!(value),
        })
    }
}

#[derive(Debug, Clone)]
pub enum ExampleAction {
    Format(ImportFormat),
    Toggle(&'static str, bool),
    Common,
    All,
    Minimal,
    Insert,
    Picker(&'static str),
    Search(String),
    Property(Option<String>),
    SetProperty(String, Option<PropertyValue>),
    SetDefault(&'static str, String, bool),
    ClearDefaults(&'static str),
    Preview,
}

const COMMON: &[&str] = &[
    "title",
    "prompt",
    "task_type",
    "priority",
    "assignee",
    "due_date",
    "module_ids",
    "label_ids",
];

#[derive(Debug)]
pub struct ImportState {
    pub fields: Vec<&'static str>,
    pub format: ImportFormat,
    pub generated: bool,
    pub defaults: ImportDefaults,
    pub picker: Option<&'static str>,
    pub query: String,
    pub property: Option<String>,
    pub preview: bool,
    pub pending: Option<u64>,
    pub retry: Option<(String, Box<AgentSchedulerCreateTaskRequest>)>,
    pub feedback: Option<Result<String, String>>,
}

impl Default for ImportState {
    fn default() -> Self {
        Self {
            fields: COMMON.to_vec(),
            format: ImportFormat::Json,
            generated: false,
            defaults: Default::default(),
            picker: None,
            query: String::new(),
            property: None,
            preview: false,
            pending: None,
            retry: None,
            feedback: None,
        }
    }
}

impl ImportState {
    pub fn clear_project_values(&mut self, editor: &mut iced::widget::text_editor::Content) {
        self.defaults = Default::default();
        self.property = None;
        self.query.clear();
        self.picker = None;
        self.feedback = None;
        self.preview = false;
        if self.generated {
            *editor = iced::widget::text_editor::Content::new();
            self.generated = false;
        }
    }

    pub fn update_example(&mut self, action: ExampleAction, empty: bool) -> bool {
        let insert = matches!(action, ExampleAction::Insert);
        match action {
            ExampleAction::Picker(key) => {
                self.property = None;
                self.picker = (self.picker != Some(key)).then_some(key);
                self.query.clear();
                return false;
            }
            ExampleAction::Search(query) => {
                self.query = query;
                return false;
            }
            ExampleAction::Preview => {
                self.preview = !self.preview;
                return false;
            }
            ExampleAction::Property(id) => {
                self.property = id;
                self.query.clear();
                return false;
            }
            ExampleAction::SetProperty(id, value) => {
                if let Some(value) = value {
                    self.defaults.properties.insert(id, value);
                    self.preview = !self.generated;
                } else {
                    self.defaults.properties.remove(&id);
                }
                self.query.clear();
            }
            ExampleAction::SetDefault(key, id, selected) => {
                self.query.clear();
                let values = self.defaults.values.entry(key).or_default();
                values.retain(|v| *v != id);
                if selected {
                    values.push(id);
                    if !self.generated {
                        self.preview = true;
                    }
                    if !self.fields.contains(&key) {
                        self.fields.push(key);
                    }
                }
            }
            ExampleAction::ClearDefaults(key) => {
                self.query.clear();
                self.defaults.values.remove(key);
                if key == "properties" {
                    self.defaults.properties.clear();
                }
            }
            ExampleAction::Toggle(key, enabled) => {
                if !enabled
                    && matches!(key, "title" | "prompt")
                    && !(self.fields.contains(&"title") && self.fields.contains(&"prompt"))
                {
                    return false;
                }
                self.fields.retain(|k| *k != key);
                if enabled {
                    self.fields.push(key);
                }
            }
            ExampleAction::Common => self.fields = COMMON.to_vec(),
            ExampleAction::All => self.fields = IMPORT_FIELDS.iter().map(|&(key, _)| key).collect(),
            ExampleAction::Minimal => self.fields = vec!["prompt"],
            ExampleAction::Format(format) => self.format = format,
            ExampleAction::Insert => self.preview = false,
        }
        if !matches!(&self.picker, Some(key) if self.fields.contains(key)) {
            self.picker = None;
            self.query.clear();
        }
        if !self.fields.contains(&"properties") {
            self.defaults.properties.clear();
            self.property = None;
        }
        self.defaults.values.retain(|key, ids| !ids.is_empty() && self.fields.contains(key));
        self.feedback = None;
        self.generated || (insert && empty)
    }

    pub fn example(&self, catalog: Catalog<'_>, i18n: I18n) -> String {
        self.example_for(self.format, catalog, i18n)
    }

    fn example_count(&self) -> usize {
        self.defaults
            .values
            .iter()
            .filter(|(key, _)| !key.ends_with("_ids"))
            .map(|(_, values)| values.len())
            .max()
            .unwrap_or(0)
            .max(2)
    }

    pub(crate) fn example_error(&self, catalog: Catalog<'_>, i18n: I18n) -> Option<&'static str> {
        let dates = |key| self.defaults.selected(key);
        let starts = dates("start_date");
        let ends = dates("due_date");
        if !starts.is_empty()
            && !ends.is_empty()
            && (0..self.example_count()).any(|i| starts[i % starts.len()] > ends[i % ends.len()])
        {
            return Some(i18n.__("截止日期不能早于开始日期"));
        }
        let times = dates("scheduled_at");
        if times.is_empty() {
            return None;
        }
        if times
            .iter()
            .any(|s| !chrono::DateTime::parse_from_rfc3339(s).is_ok_and(|v| v > Local::now()))
        {
            return Some(i18n.__("请输入有效的未来日期和时间"));
        }
        if let Some(workflow) = catalog.settings.and_then(TaskBoardSettings::workflow) {
            let statuses = dates("status");
            if workflow.selectable_statuses().any(|s| {
                s.is_terminal
                    && if statuses.is_empty() {
                        s.key == workflow.initial_status_key
                    } else {
                        statuses.contains(&s.key)
                    }
            }) {
                return Some(i18n.__("请选择非终态以设置定时任务"));
            }
        }
        None
    }

    fn example_for(&self, format: ImportFormat, catalog: Catalog<'_>, i18n: I18n) -> String {
        let keys = IMPORT_FIELDS
            .iter()
            .map(|&(key, _)| key)
            .filter(|key| self.fields.contains(key))
            .collect::<Vec<_>>();
        let today = Local::now().date_naive();
        let count = self.example_count();
        let workflow = catalog.settings.and_then(TaskBoardSettings::workflow);
        let rows = (0..count)
            .map(|index| {
                let first = index % 2 == 0;
                let chosen = |key| self.defaults.example_value(key, index);
                let date = |key| chosen(key).and_then(|v| v.as_str()?.parse::<NaiveDate>().ok());
                let start = date("start_date").unwrap_or_else(|| {
                    let start = today + Days::new(if first { 0 } else { 2 });
                    date("due_date").map_or(start, |due| due.min(start))
                });
                let status = chosen("status").unwrap_or_else(|| {
                    json!(
                        workflow
                            .as_ref()
                            .map(|w| w.initial_status_key.as_str())
                            .unwrap_or_default()
                    )
                });
                let terminal = workflow.as_ref().is_some_and(|w| {
                    w.selectable_statuses()
                        .any(|s| Some(s.key.as_str()) == status.as_str() && s.is_terminal)
                });
                keys.iter()
                    .map(|&key| {
                        if let Some(value) = chosen(key) {
                            return value;
                        }
                        if key == "scheduled_at" && terminal {
                            return json!("");
                        }
                        match key {
                            "title" | "prompt" => json!(sample_text(key, first, i18n)),
                            "task_type" => json!(if first { "production_bug" } else { "testing" }),
                            "priority" => json!(if first { 900 } else { 700 }),
                            "assignee" => json!(if first { "Alex" } else { "Sam" }),
                            "start_date" => json!(start.to_string()),
                            "due_date" => json!((start + Days::new(2)).to_string()),
                            "title_color" => json!(if first { "#D97706" } else { "#2563EB" }),
                            "label_ids" | "module_ids" | "release_ids" | "affected_version_ids" => {
                                json!([])
                            }
                            "properties" => catalog.property_example(i18n),
                            "scheduled_at" => json!(format!(
                                "{}T09:00:00Z",
                                today + Days::new(if first { 1 } else { 3 })
                            )),
                            "status" => status.clone(),
                            "resolution" => json!("unresolved"),
                            "archived" => json!(false),
                            _ => unreachable!("unknown import field"),
                        }
                    })
                    .collect::<Vec<Value>>()
            })
            .collect::<Vec<_>>();
        format.example(&keys, &rows)
    }
}

fn sample_text(key: &str, first: bool, i18n: I18n) -> &'static str {
    i18n.__(match (key, first) {
        ("title", true) => "修复登录超时",
        ("title", false) => "补充登录回归测试",
        (_, true) => "排查登录接口的超时原因，修复后记录响应时间。",
        (_, false) => "覆盖正常登录、密码错误和超时重试三种场景。",
    })
}

#[derive(Clone, Copy, Default)]
pub struct Catalog<'a> {
    pub project: Option<&'a str>,
    pub defaults: Option<&'a ImportDefaults>,
    pub tasks: &'a [Task],
    pub loading: bool,
    pub failed: bool,
    pub settings: Option<&'a TaskBoardSettings>,
    pub labels: &'a [Label],
    pub modules: &'a [Module],
    pub releases: &'a [Release],
    pub properties: &'a [Property],
}

impl<'a> Catalog<'a> {
    pub fn for_board(board: &'a crate::state::State) -> Self {
        let create = &board.create;
        if create.project_path.is_some() {
            return Self {
                project: create.project_path.as_deref(),
                defaults: Some(&board.import.defaults),
                tasks: &create.candidate_tasks,
                loading: create.candidates_loading,
                failed: create.candidates_error.is_some(),
                settings: create.settings.as_ref(),
                labels: &create.labels,
                modules: &create.modules,
                releases: &create.releases,
                properties: &create.properties,
            };
        }
        Self {
            project: None,
            defaults: Some(&board.import.defaults),
            tasks: &board.task_board_tasks,
            loading: board.task_board_loading,
            failed: false,
            settings: Some(&board.task_board_settings),
            labels: &board.task_labels,
            modules: &board.task_modules,
            releases: &board.task_releases,
            properties: &board.task_properties,
        }
    }
}

pub(crate) fn tasks_from_import_content(
    content: &str,
    catalog: Catalog<'_>,
    i18n: I18n,
) -> Result<Vec<Task>, String> {
    let defaults = catalog.defaults.map(ImportDefaults::for_import).unwrap_or_default();
    let rows = desktop_task_model::parse_task_import_with_defaults(content, i18n, &defaults)?;
    if rows.is_empty() {
        return Err(i18n.__("没有可导入的任务").to_owned());
    }
    let settings = catalog.settings.ok_or_else(|| i18n.__("请选择项目后创建任务").to_owned())?;
    let workflow = settings.workflow().ok_or_else(|| i18n.__("无法加载项目工作流").to_owned())?;
    rows.into_iter()
        .enumerate()
        .map(|(index, record)| {
            task_from_record(record, settings.default_priority, &workflow, catalog, i18n)
                .map_err(|e| import_item_error(i18n, index + 1, &e))
        })
        .collect()
}

impl<'a> Catalog<'a> {
    pub(crate) fn entries(self, key: &str) -> impl Iterator<Item = &'a Label> + Clone {
        let labels = if key == "label_ids" { self.labels } else { &[] };
        let modules = if key == "module_ids" { self.modules } else { &[] };
        let releases =
            if matches!(key, "release_ids" | "affected_version_ids") { self.releases } else { &[] };
        labels
            .iter()
            .chain(modules.iter().map(|module| &module.definition))
            .chain(releases.iter().map(|release| &release.definition))
            .filter(|item| !item.archived)
    }

    fn resolve_ids(
        self,
        key: &str,
        values: Option<Vec<String>>,
        i18n: I18n,
    ) -> Result<Vec<String>, String> {
        let values = values.unwrap_or_default();
        if values.is_empty() {
            return Ok(Vec::new());
        }
        let directory = self.entries(key);
        let mut ids = Vec::new();
        for value in values {
            let mut active = directory.clone();
            let item = active
                .clone()
                .find(|item| item.id == value)
                .or_else(|| {
                    let mut matches = active.by_ref().filter(|item| item.name == value);
                    let item = matches.next()?;
                    matches.next().is_none().then_some(item)
                })
                .ok_or_else(|| {
                    format!("{} · {key}", i18n.__("请填写项目中有效的 ID 或唯一名称"))
                })?;
            if !ids.contains(&item.id) {
                ids.push(item.id.clone());
            }
        }
        Ok(ids)
    }
}

fn task_from_record(
    row: TaskImportRecord,
    priority: u32,
    workflow: &desktop_task_model::TaskWorkflow,
    catalog: Catalog<'_>,
    i18n: I18n,
) -> Result<Task, String> {
    if row.title.is_empty() && row.prompt.is_empty() {
        return Err(i18n.__("请填写 title 或 prompt").to_owned());
    }

    if row
        .assignee
        .as_ref()
        .is_some_and(|name| name.chars().count() > 120 || name.chars().any(char::is_control))
    {
        return Err(format!("{} · assignee", i18n.__("字段值无效")));
    }
    let status = workflow
        .selectable_statuses()
        .find(|status| {
            row.status.as_ref().map_or_else(
                || status.key == workflow.initial_status_key,
                |value| {
                    status.key.eq_ignore_ascii_case(value)
                        || status.label == *value
                        || i18n.__(&status.label) == value
                },
            )
        })
        .ok_or_else(|| i18n.__("请选择可用的任务状态").to_owned())?;
    for (key, value) in [("start_date", &row.start_date), ("due_date", &row.due_date)] {
        if let Some(date) = value
            && (date.len() != 10 || chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d").is_err())
        {
            return Err(format!("{key} · {}", i18n.__("日期格式为 YYYY-MM-DD")));
        }
    }
    if row.start_date.as_ref().zip(row.due_date.as_ref()).is_some_and(|(start, due)| start > due) {
        return Err(i18n.__("截止日期不能早于开始日期").to_owned());
    }
    if let Some(time) = &row.scheduled_at {
        if status.is_terminal {
            return Err(i18n.__("请选择非终态以设置定时任务").to_owned());
        }
        if !chrono::DateTime::parse_from_rfc3339(time).is_ok_and(|date| date > Local::now()) {
            return Err(format!(
                "scheduled_at · {} (RFC 3339)",
                i18n.__("请输入有效的未来日期和时间")
            ));
        }
    }
    let mut task = Task::new(row.priority.unwrap_or(priority));
    task.status = status.status;
    task.task_type = row.task_type;
    task.description = row.title;
    task.prompt = if row.prompt.is_empty() { task.description.clone() } else { row.prompt };
    task.assignee = row.assignee.unwrap_or_default();
    task.title_color = row.title_color;
    task.start_date = row.start_date;
    task.due_date = row.due_date;
    task.scheduled_at = row.scheduled_at;
    task.archived = row.archived;
    task.resolved = row.resolution == Some(TaskResolution::Resolved);
    task.resolution = row.resolution;
    task.label_ids = catalog.resolve_ids("label_ids", row.label_ids, i18n)?;
    task.module_ids = catalog.resolve_ids("module_ids", row.module_ids, i18n)?;
    task.affected_version_ids =
        catalog.resolve_ids("affected_version_ids", row.affected_version_ids, i18n)?;
    task.release_ids = catalog.resolve_ids("release_ids", row.release_ids, i18n)?;
    task.properties = row.properties;
    if row.model.as_deref() == Some(desktop_task_model::TASK_MODEL_ACP_NATIVE) {
        task.model = desktop_task_model::TASK_MODEL_ACP_NATIVE.to_owned();
        task.agent = row.agent;
        task.acp_agent = row.acp_agent;
        task.apply_native_selection(row.acp_native_selection);
    }
    Ok(task)
}

pub fn requests(
    content: &str,
    catalog: Catalog<'_>,
    i18n: I18n,
) -> Result<Vec<AgentSchedulerCreateTaskRequest>, String> {
    use crate::helpers::execution::{
        agent_scheduler_new_board_task_request, board_accepts_native_selection,
    };
    let tasks = tasks_from_import_content(content, catalog, i18n)?;
    let settings = catalog.settings.expect("validated import project");
    let workflow = settings.workflow().ok_or_else(|| i18n.__("无法加载项目工作流").to_owned())?;
    tasks
        .into_iter()
        .enumerate()
        .map(|(index, task)| {
            if !board_accepts_native_selection(
                settings,
                task.status,
                task.agent.as_deref(),
                task.acp_native_selection.as_ref(),
            ) {
                return Err(import_item_error(
                    i18n,
                    index + 1,
                    i18n.__("该任务由工作流接管，请在阶段交接中修改原生选项。"),
                ));
            }
            let details = AgentSchedulerTaskBoardCreateDetailsDto {
                task_type: Some(task.task_type),
                title_color: task.title_color,
                resolution: task.resolution,
                resolved: task.resolved,
                archived: task.archived,
                start_date: task.start_date.clone(),
                due_date: task.due_date.clone(),
                properties: task
                    .properties
                    .iter()
                    .map(|(key, val)| (key.clone(), Some(val.clone())))
                    .collect(),
                ..Default::default()
            };
            let mut request =
                agent_scheduler_new_board_task_request(&task, &settings.workflow_id, &details);
            if !task.description.is_empty() {
                request.title.clone_from(&task.description);
            }
            let status = workflow
                .status_definition(task.status)
                .ok_or_else(|| i18n.__("请选择可用的任务状态").to_owned())?;
            request.metadata["task_board.status_key"] = json!(status.key);
            for (key, ids) in [
                (TASK_LABEL_IDS_METADATA_KEY, &task.label_ids),
                (TASK_MODULE_IDS_METADATA_KEY, &task.module_ids),
            ] {
                if !ids.is_empty() {
                    request.metadata[key] = json!(ids);
                }
            }
            for field in desktop_task_model::TaskVersionField::ALL {
                let ids = task.version_ids(field);
                if !ids.is_empty() {
                    request.metadata[field.metadata_key()] = json!(ids);
                }
            }
            request.next_scheduled_at = task.scheduled_at;
            Ok(request)
        })
        .collect()
}

#[cfg(test)]
#[path = "import_tests.rs"]
mod tests;
