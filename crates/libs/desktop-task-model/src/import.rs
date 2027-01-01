use super::{AcpNativeSelection, ReasoningEffortDto, TaskResolution, TaskType};
use config_ui::DesktopLocale;
use desktop_i18n::{I18n, tasks::task_type_label};
use serde_json::{Map, Value};
use vw_api_agent_scheduler::AgentSchedulerTaskPropertyValues;

pub fn task_type_source(kind: TaskType) -> &'static str {
    match kind {
        TaskType::Task => "任务",
        TaskType::Requirement => "需求",
        TaskType::Story => "故事",
        TaskType::ProductionBug => "线上缺陷",
        TaskType::DevelopmentBug => "开发缺陷",
        TaskType::Architecture => "架构",
        TaskType::Design => "设计",
        TaskType::Backend => "后端",
        TaskType::Frontend => "前端",
        TaskType::Database => "数据库",
        TaskType::Refactor => "重构",
        TaskType::CodeReview => "代码审核",
        TaskType::Testing => "测试",
        TaskType::Implementation => "实施",
        TaskType::Release => "上线",
        TaskType::Rollback => "回滚",
        TaskType::Operations => "运维",
        TaskType::Documentation => "文档",
        TaskType::Meeting => "会议",
        TaskType::Sharing => "分享",
        TaskType::Announcement => "公告",
        TaskType::Notification => "通知",
        TaskType::Blog => "博客",
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskImportRecord {
    pub title: String,
    pub prompt: String,
    pub task_type: TaskType,
    pub priority: Option<u32>,
    pub assignee: Option<String>,
    pub status: Option<String>,
    pub start_date: Option<String>,
    pub due_date: Option<String>,
    pub scheduled_at: Option<String>,
    pub title_color: Option<[u8; 3]>,
    pub label_ids: Option<Vec<String>>,
    pub module_ids: Option<Vec<String>>,
    pub affected_version_ids: Option<Vec<String>>,
    pub release_ids: Option<Vec<String>>,
    pub properties: AgentSchedulerTaskPropertyValues,
    pub resolution: Option<TaskResolution>,
    pub archived: bool,
    /// Missing keeps the selection, explicit null resets to the backend default.
    pub acp_native_selection: Option<Option<AcpNativeSelection>>,
    pub model: Option<String>,
    pub agent: Option<String>,
    pub acp_agent: Option<String>,
    pub reasoning_effort: Option<ReasoningEffortDto>,
}

pub const IMPORT_FIELDS: &[(&str, &str)] = &[
    ("title", "任务名称"),
    ("prompt", "任务需求"),
    ("task_type", "任务类型"),
    ("priority", "优先级"),
    ("assignee", "负责人"),
    ("due_date", "截止日期"),
    ("start_date", "开始日期"),
    ("status", "任务状态"),
    ("title_color", "标题颜色"),
    ("label_ids", "标签"),
    ("module_ids", "模块"),
    ("affected_version_ids", "影响版本"),
    ("release_ids", "发布版本"),
    ("properties", "自定义属性"),
    ("scheduled_at", "定时执行"),
    ("resolution", "解决结果"),
    ("archived", "已归档"),
];

fn field_key(raw: &str) -> String {
    let key = raw.trim().to_ascii_lowercase();
    if IMPORT_FIELDS.iter().any(|&(field, _)| field == key) {
        return key;
    }
    let tw = I18n::new(DesktopLocale::TraditionalChinese);
    if let Some((key, _)) =
        IMPORT_FIELDS.iter().find(|(_, label)| key == *label || key == tw.__(label))
    {
        return (*key).to_owned();
    }
    match key.as_str() {
        "name" | "description" | "标题" | "標題" | "名称" | "名稱" => "title",
        "提示词" | "提示詞" | "需求" => "prompt",
        "type" | "类型" | "類型" => "task_type",
        "状态" | "狀態" => "status",
        "指派给" | "指派給" => "assignee",
        "labels" => "label_ids",
        "modules" => "module_ids",
        "affected_versions" => "affected_version_ids",
        "releases" | "发布" | "發布" => "release_ids",
        "模型" => "model",
        "代理" => "agent",
        "智能体" | "智能體" | "acp智能体" | "acp智能體" => "acp_agent",
        "推理强度" | "推理強度" => "reasoning_effort",
        _ => return key,
    }
    .to_owned()
}

fn parse_type(value: &str) -> Option<TaskType> {
    let key = value.to_ascii_lowercase().replace([' ', '-'], "_");
    TaskType::ALL.into_iter().find(|kind| {
        kind.as_str() == key
            || [
                DesktopLocale::SimplifiedChinese,
                DesktopLocale::TraditionalChinese,
                DesktopLocale::English,
            ]
            .into_iter()
            .any(|locale| {
                task_type_label(I18n::new(locale), task_type_source(*kind))
                    .eq_ignore_ascii_case(value)
            })
    })
}

fn color(value: &Value) -> Option<[u8; 3]> {
    if let Some(text) = value.as_str() {
        let hex = text.trim().trim_start_matches('#');
        if hex.len() == 6 && hex.bytes().all(|v| v.is_ascii_hexdigit()) {
            let [_, r, g, b] = u32::from_str_radix(hex, 16).ok()?.to_be_bytes();
            return Some([r, g, b]);
        }
        return serde_json::from_str(text).ok();
    }
    serde_json::from_value(value.clone()).ok()
}

pub fn import_item_error(i18n: I18n, index: usize, error: &str) -> String {
    i18n.sprintf("第 %u 项 · %s", &[index.into(), error.into()])
}

fn record(
    row: Map<String, Value>,
    defaults: &Map<String, Value>,
    i18n: I18n,
) -> Result<TaskImportRecord, String> {
    let invalid = |key: &str| format!("{} · {key}", i18n.__("字段值无效"));
    let mut fields = Map::new();
    for (key, value) in row {
        let key = field_key(&key);
        if key.is_empty() {
            continue;
        }
        if !IMPORT_FIELDS.iter().any(|&(name, _)| key == name)
            && !matches!(
                key.as_str(),
                "model" | "agent" | "acp_agent" | "acp_native_selection" | "reasoning_effort"
            )
        {
            return Err(format!(
                "{} · {}",
                i18n.__("无法识别的字段"),
                key.chars().take(48).collect::<String>()
            ));
        }
        if fields.insert(key.clone(), value).is_some() {
            return Err(format!("{} · {key}", i18n.__("字段重复")));
        }
    }
    // Apply defaults after header normalization, before the shared field validators.
    // An explicit false, [] or {} must never be replaced.
    let present = |v: &&Value| !v.is_null() && !v.as_str().is_some_and(|s| s.trim().is_empty());
    let has_content =
        ["title", "prompt"].iter().any(|key| fields.get(*key).filter(present).is_some());
    let get = |key: &str| {
        fields.get(key).filter(present).or_else(|| {
            if !has_content || key == "task_type" {
                None
            } else {
                defaults.get(key).filter(present)
            }
        })
    };
    let string = |key: &str| get(key).and_then(Value::as_str).map(|s| s.trim().to_owned());
    let structured = |key: &str| -> Result<Option<Value>, String> {
        match get(key) {
            Some(Value::String(s)) => serde_json::from_str(s).map(Some).map_err(|_| invalid(key)),
            value => Ok(value.cloned()),
        }
    };
    let ids = |key: &str| -> Result<Option<Vec<String>>, String> {
        let values: Vec<String> = match get(key) {
            None => return Ok(None),
            Some(Value::String(s)) if !s.trim_start().starts_with('[') => {
                s.split(['|', ';', '；', ',', '，']).map(str::to_owned).collect()
            }
            _ => serde_json::from_value(structured(key)?.unwrap_or_default())
                .map_err(|_| invalid(key))?,
        };
        let mut ids = Vec::new();
        for value in values {
            let value = value.trim().to_owned();
            if !value.is_empty() && !ids.contains(&value) {
                ids.push(value);
            }
        }
        Ok(Some(ids))
    };
    for key in ["title", "prompt", "assignee", "start_date", "due_date", "scheduled_at", "status"] {
        if get(key).is_some_and(|v| !v.is_string()) {
            return Err(invalid(key));
        }
    }
    let priority = get("priority")
        .map(|v| {
            let number = match v {
                Value::String(s) => s.trim().parse().ok(),
                _ => v.as_u64().and_then(|n| u32::try_from(n).ok()),
            };
            number.filter(|&n| n > 0).ok_or_else(|| i18n.__("优先级必须为正整数").to_owned())
        })
        .transpose()?;
    let task_type = match get("task_type") {
        None => TaskType::Task,
        Some(v) => {
            v.as_str().and_then(|s| parse_type(s.trim())).ok_or_else(|| invalid("task_type"))?
        }
    };
    let archived = match get("archived") {
        None => false,
        Some(Value::Bool(v)) => *v,
        Some(Value::String(s)) => match s.trim().to_ascii_lowercase().as_str() {
            "true" | "1" | "是" => true,
            "false" | "0" | "否" => false,
            _ => return Err(invalid("archived")),
        },
        _ => return Err(invalid("archived")),
    };
    let reasoning_effort = match get("reasoning_effort") {
        None => None,
        Some(Value::String(s)) => Some(
            serde_json::from_value(Value::String(s.trim().to_ascii_lowercase()))
                .map_err(|_| format!("{}: {}", i18n.__("非法 reasoning_effort 值"), s.trim()))?,
        ),
        Some(_) => return Err(i18n.__("非法 reasoning_effort 值: 必须是字符串或 null").to_owned()),
    };
    let selection = if fields.get("acp_native_selection") == Some(&Value::Null) {
        Some(None)
    } else {
        structured("acp_native_selection")?
            .map(serde_json::from_value)
            .transpose()
            .map_err(|_| invalid("acp_native_selection"))?
    };
    let result = TaskImportRecord {
        title: string("title").unwrap_or_default(),
        prompt: string("prompt").unwrap_or_default(),
        task_type,
        priority,
        assignee: string("assignee"),
        status: string("status"),
        start_date: string("start_date"),
        due_date: string("due_date"),
        scheduled_at: string("scheduled_at"),
        title_color: get("title_color")
            .map(|v| color(v).ok_or_else(|| invalid("title_color")))
            .transpose()?,
        label_ids: ids("label_ids")?,
        module_ids: ids("module_ids")?,
        affected_version_ids: ids("affected_version_ids")?,
        release_ids: ids("release_ids")?,
        properties: structured("properties")?
            .map(serde_json::from_value)
            .transpose()
            .map_err(|_| invalid("properties"))?
            .unwrap_or_default(),
        resolution: get("resolution")
            .map(|v| serde_json::from_value(v.clone()))
            .transpose()
            .map_err(|_| invalid("resolution"))?,
        archived,
        acp_native_selection: selection,
        model: string("model"),
        agent: string("agent"),
        acp_agent: string("acp_agent"),
        reasoning_effort,
    };
    if let Some(Some(selection)) = &result.acp_native_selection {
        vw_api_agent_scheduler::validate_task_native_selection(
            selection,
            result.model.as_deref(),
            result.acp_agent.as_deref(),
            result.reasoning_effort.is_some(),
        )?;
    }
    Ok(result)
}

pub fn parse_task_import_content(content: &str) -> Result<Vec<TaskImportRecord>, String> {
    parse_task_import(content, I18n::new(DesktopLocale::SimplifiedChinese))
}

pub fn parse_task_import(content: &str, i18n: I18n) -> Result<Vec<TaskImportRecord>, String> {
    parse_task_import_with_defaults(content, i18n, &Map::new())
}

pub fn parse_task_import_with_defaults(
    content: &str,
    i18n: I18n,
    defaults: &Map<String, Value>,
) -> Result<Vec<TaskImportRecord>, String> {
    let content = content.trim_start_matches('\u{feff}').trim_start_matches(['\n', '\r']);
    if content.trim().is_empty() {
        return Err(i18n.__("导入内容为空").to_owned());
    }
    if content.trim_start().starts_with(['[', '{']) {
        let value = serde_json::from_str::<Value>(content).map_err(|e| {
            i18n.sprintf(
                "JSON 格式错误（第 %u 行，第 %u 列）",
                &[e.line().into(), e.column().into()],
            )
        })?;
        let Value::Array(rows) = value else {
            return Err(i18n.__("JSON 导入内容必须是数组").to_owned());
        };
        return rows
            .into_iter()
            .enumerate()
            .map(|(index, item)| {
                match item {
                    Value::Object(row) => record(row, defaults, i18n),
                    _ => Err(i18n.__("JSON 导入数组的每一项必须是对象").to_owned()),
                }
                .map_err(|e| import_item_error(i18n, index + 1, &e))
            })
            .collect();
    }
    let delimiter =
        if content.lines().next().is_some_and(|s| s.contains('\t')) { b'\t' } else { b',' };
    let mut reader = csv::ReaderBuilder::new()
        .delimiter(delimiter)
        .flexible(true)
        .trim(csv::Trim::All)
        .from_reader(content.as_bytes());
    let headers: Vec<_> = reader
        .headers()
        .map_err(|_| i18n.__("无法读取表头").to_owned())?
        .iter()
        .map(field_key)
        .collect();
    if !headers.iter().any(|key| matches!(key.as_str(), "title" | "prompt")) {
        return Err(i18n.__("导入内容缺少 prompt 或 title 字段").to_owned());
    }
    for (i, key) in headers.iter().enumerate() {
        if !key.is_empty() && headers[..i].contains(key) {
            return Err(format!("{} · {key}", i18n.__("字段重复")));
        }
    }
    let mut records = Vec::new();
    for row in reader.records() {
        let cells = row.map_err(|_| i18n.__("无法读取导入行").to_owned())?;
        if cells.iter().all(str::is_empty) {
            continue;
        }
        if cells.iter().skip(headers.len()).any(|s| !s.is_empty()) {
            return Err(import_item_error(
                i18n,
                records.len() + 1,
                i18n.__("请检查多余的列或未加引号的逗号"),
            ));
        }
        let row = headers
            .iter()
            .cloned()
            .zip(cells.iter().map(|s| Value::String(s.to_owned())))
            .collect();
        records.push(
            record(row, defaults, i18n)
                .map_err(|e| import_item_error(i18n, records.len() + 1, &e))?,
        );
    }
    Ok(records)
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ImportFormat {
    #[default]
    Json,
    Csv,
    Tsv,
}

impl ImportFormat {
    pub fn example(self, keys: &[&str], rows: &[Vec<Value>]) -> String {
        if self == Self::Json {
            let objects = rows
                .iter()
                .map(|row| {
                    let pairs = keys
                        .iter()
                        .zip(row)
                        .map(|(key, value)| format!("    \"{key}\": {value}"))
                        .collect::<Vec<_>>()
                        .join(",\n");
                    format!("  {{\n{pairs}\n  }}")
                })
                .collect::<Vec<_>>()
                .join(",\n");
            return format!("[\n{objects}\n]");
        }
        let delimiter = if self == Self::Csv { b',' } else { b'\t' };
        let mut writer = csv::WriterBuilder::new().delimiter(delimiter).from_writer(Vec::new());
        writer.write_record(keys).expect("example header");
        for row in rows {
            writer
                .write_record(row.iter().map(|v| match v {
                    Value::String(s) => s.clone(),
                    Value::Array(ids) if !ids.is_empty() && ids.iter().all(Value::is_string) => {
                        ids.iter().filter_map(Value::as_str).collect::<Vec<_>>().join("|")
                    }
                    _ => v.to_string(),
                }))
                .expect("example row");
        }
        String::from_utf8(writer.into_inner().expect("in-memory CSV"))
            .expect("UTF-8")
            .trim_end_matches('\n')
            .to_owned()
    }
}

// Keep the user's original columns and quoted multi-line cells when a gateway write fails.
pub fn remaining_import(content: &str, created: usize) -> Option<String> {
    let content = content.trim_start_matches('\u{feff}').trim_start_matches(['\n', '\r']);
    if content.trim_start().starts_with('[') {
        let rows: Vec<Value> = serde_json::from_str(content).ok()?;
        return serde_json::to_string_pretty(rows.get(created..)?).ok();
    }
    let header = content.lines().next()?;
    let delimiter = if header.contains('\t') { b'\t' } else { b',' };
    let mut reader = csv::ReaderBuilder::new()
        .delimiter(delimiter)
        .flexible(true)
        .trim(csv::Trim::All)
        .from_reader(content.as_bytes());
    let row = reader
        .records()
        .filter_map(Result::ok)
        .filter(|row| !row.iter().all(str::is_empty))
        .nth(created)?;
    let position = usize::try_from(row.position()?.byte()).ok()?;
    Some(format!("{header}\n{}", content.get(position..)?.trim_start_matches(['\r', '\n'])))
}
