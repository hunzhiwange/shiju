use super::*;
use crate::work_views::{TaskFlag, WorkPriorityLevel};
use chrono::{NaiveDateTime, TimeZone};
use desktop_task_model::TaskType;

pub(crate) struct Choices<'a> {
    pub key: &'static str,
    pub property: Option<&'a Property>,
    pub options: Vec<(String, String)>,
    pub selected: Vec<String>,
    pub custom: Option<&'static str>,
}

fn dates(i18n: I18n, scheduled: bool) -> Vec<(String, String)> {
    let today = Local::now().date_naive();
    [(0, "今天"), (1, "明天"), (3, "三天后"), (7, "一周后")]
        .into_iter()
        .filter_map(|(days, label)| {
            let date = today + Days::new(days);
            let value = if scheduled {
                let time = Local.from_local_datetime(&date.and_hms_opt(9, 0, 0)?).single()?;
                if time <= Local::now() {
                    return None;
                }
                time.to_rfc3339()
            } else {
                date.to_string()
            };
            Some((i18n.__(label).to_owned(), value))
        })
        .collect()
}

impl<'a> Catalog<'a> {
    pub(super) fn assignees(self) -> Vec<String> {
        self.tasks
            .iter()
            .filter(|task| !task.archived && !task.deleted)
            .map(|task| task.assignee.trim())
            .filter(|name| !name.is_empty())
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .map(str::to_owned)
            .collect()
    }

    pub(crate) fn options(self, key: &str, i18n: I18n) -> Vec<(String, String)> {
        let same = |value: String| (value.clone(), value);
        match key {
            "title" | "prompt" => {
                [true, false].map(|first| same(sample_text(key, first, i18n).to_owned())).to_vec()
            }
            "task_type" => TaskType::ALL
                .into_iter()
                .map(|kind| (crate::task_type::label(i18n, kind).into(), kind.as_str().into()))
                .collect(),
            "priority" => WorkPriorityLevel::ALL
                .into_iter()
                .zip([999, 100, 250, 500, 750])
                .map(|(level, rank)| (i18n.__(level.label()).into(), rank.to_string()))
                .collect(),
            "status" => self
                .settings
                .and_then(TaskBoardSettings::workflow)
                .map(|w| {
                    w.selectable_statuses()
                        .map(|s| (i18n.__(&s.label).to_owned(), s.key.clone()))
                        .collect()
                })
                .unwrap_or_default(),
            "assignee" => self.assignees().into_iter().map(same).collect(),
            "resolution" => TaskFlag::Resolution
                .options()
                .iter()
                .map(|flag| (i18n.__(flag.label()).to_owned(), flag.filter_key().to_owned()))
                .collect(),
            "archived" => vec![
                (i18n.__("未归档").into(), "false".into()),
                (i18n.__("已归档").into(), "true".into()),
            ],
            "start_date" | "due_date" | "scheduled_at" => dates(i18n, key == "scheduled_at"),
            "title_color" => [
                "#4D7CFE", "#14B8A6", "#22C55E", "#EAB308", "#F97316", "#EF4444", "#EC4899",
                "#64748B",
            ]
            .into_iter()
            .map(|s| same(s.to_owned()))
            .collect(),
            "properties" => self
                .properties
                .iter()
                .filter(|p| !p.archived)
                .map(|p| (p.name.clone(), p.id.clone()))
                .collect(),
            _ => self.entries(key).map(|entry| (entry.name.clone(), entry.id.clone())).collect(),
        }
    }

    pub(crate) fn choices(self, state: &ImportState, key: &'static str, i18n: I18n) -> Choices<'a> {
        let property = self
            .properties
            .iter()
            .find(|p| key == "properties" && !p.archived && Some(&p.id) == state.property.as_ref());
        let (mut options, selected, custom) = if let Some(p) = property {
            let selected = match state.defaults.properties.get(&p.id) {
                Some(
                    PropertyValue::MultiSelect(v)
                    | PropertyValue::MultiMember(v)
                    | PropertyValue::TextList(v)
                    | PropertyValue::LinkList(v),
                ) => v.clone(),
                Some(PropertyValue::Checkbox(v)) => vec![v.to_string()],
                Some(
                    PropertyValue::SingleSelect(v)
                    | PropertyValue::Date(v)
                    | PropertyValue::Text(v)
                    | PropertyValue::Number(v)
                    | PropertyValue::Link(v)
                    | PropertyValue::Member(v),
                ) => vec![v.clone()],
                None => vec![],
            };
            let (options, custom) = match p.kind {
                Kind::SingleSelect | Kind::MultiSelect => (
                    p.options
                        .iter()
                        .filter(|v| !v.archived)
                        .map(|v| (v.name.clone(), v.id.clone()))
                        .collect(),
                    None,
                ),
                Kind::Checkbox => (
                    vec![
                        (i18n.__("是").into(), "true".into()),
                        (i18n.__("否").into(), "false".into()),
                    ],
                    None,
                ),
                Kind::Member | Kind::MultiMember => (
                    self.options("assignee", i18n)
                        .into_iter()
                        .filter(|(_, id)| !id.contains(char::is_whitespace))
                        .collect(),
                    Some("输入成员 ID"),
                ),
                Kind::Date => (dates(i18n, false), Some("输入日期 YYYY-MM-DD")),
                Kind::Number => (Vec::new(), Some("输入数字")),
                Kind::Link | Kind::LinkList => (Vec::new(), Some("输入 HTTP 或 HTTPS 链接")),
                Kind::Text | Kind::TextList => (Vec::new(), Some("输入文本")),
            };
            (options, selected, custom)
        } else {
            let custom = match key {
                "title" | "prompt" => Some("输入自定义文本"),
                "assignee" => Some("搜索或输入负责人"),
                "priority" => Some("输入正整数"),
                "start_date" | "due_date" => Some("输入日期 YYYY-MM-DD"),
                "scheduled_at" => Some("本地时间 YYYY-MM-DD HH:mm 或 RFC 3339"),
                "title_color" => Some("输入颜色 #RRGGBB"),
                _ => None,
            };
            let selected = if key == "properties" {
                state.defaults.properties.keys().cloned().collect()
            } else {
                state.defaults.selected(key).to_vec()
            };
            (self.options(key, i18n), selected, custom)
        };
        for value in &selected {
            if !options.iter().any(|(_, id)| id == value) {
                options.push((value.clone(), value.clone()));
            }
        }
        Choices { key, property, options, selected, custom }
    }
}

impl Choices<'_> {
    pub fn custom_value(&self, input: &str) -> Option<String> {
        let input = input.trim();
        if self.custom.is_none() || input.is_empty() {
            return None;
        }
        match (self.key, self.property.map(|p| p.kind)) {
            ("priority", _) => input.parse::<u32>().ok().filter(|n| *n > 0).map(|n| n.to_string()),
            ("assignee", _)
                if input.chars().count() > 120 || input.chars().any(char::is_control) =>
            {
                None
            }
            ("title_color", _) => {
                let raw = input.strip_prefix('#').unwrap_or(input);
                (raw.len() == 6 && raw.bytes().all(|v| v.is_ascii_hexdigit()))
                    .then(|| format!("#{}", raw.to_ascii_uppercase()))
            }
            ("start_date" | "due_date", _) | (_, Some(Kind::Date)) => {
                let date = input.parse::<NaiveDate>().ok()?;
                (input.len() == 10 && !input.starts_with("0000") && date.to_string() == input)
                    .then(|| input.to_owned())
            }
            ("scheduled_at", _) => {
                let date = chrono::DateTime::parse_from_rfc3339(input).ok().or_else(|| {
                    let local = NaiveDateTime::parse_from_str(input, "%Y-%m-%d %H:%M").ok()?;
                    Local.from_local_datetime(&local).single().map(|dt| dt.fixed_offset())
                })?;
                (date > Local::now()).then(|| date.to_rfc3339())
            }
            (_, Some(Kind::Number)) => {
                input.parse::<serde_json::Number>().ok().map(|n| n.to_string())
            }
            (_, Some(Kind::Member | Kind::MultiMember)) if input.contains(char::is_whitespace) => {
                None
            }
            (_, Some(Kind::Link | Kind::LinkList)) => {
                let host = input
                    .strip_prefix("https://")
                    .or_else(|| input.strip_prefix("http://"))?
                    .split(['/', '?', '#'])
                    .next()?;
                (!host.is_empty() && !host.contains('@') && !input.contains(char::is_whitespace))
                    .then(|| input.to_owned())
            }
            _ => Some(input.to_owned()),
        }
    }

    pub fn toggle(&self, value: &str, checked: bool) -> ExampleAction {
        let Some(property) = self.property else {
            return if self.key == "properties" {
                ExampleAction::Property(Some(value.to_owned()))
            } else {
                ExampleAction::SetDefault(self.key, value.to_owned(), checked)
            };
        };
        let mut values = self.selected.clone();
        values.retain(|v| v != value);
        if checked {
            values.push(value.to_owned());
        }
        let next = match property.kind {
            Kind::MultiSelect => (!values.is_empty()).then_some(PropertyValue::MultiSelect(values)),
            Kind::MultiMember => (!values.is_empty()).then_some(PropertyValue::MultiMember(values)),
            Kind::TextList => (!values.is_empty()).then_some(PropertyValue::TextList(values)),
            Kind::LinkList => (!values.is_empty()).then_some(PropertyValue::LinkList(values)),
            _ if !checked => None,
            Kind::SingleSelect => Some(PropertyValue::SingleSelect(value.into())),
            Kind::Date => Some(PropertyValue::Date(value.into())),
            Kind::Text => Some(PropertyValue::Text(value.into())),
            Kind::Number => Some(PropertyValue::Number(value.into())),
            Kind::Checkbox => Some(PropertyValue::Checkbox(value == "true")),
            Kind::Link => Some(PropertyValue::Link(value.into())),
            Kind::Member => Some(PropertyValue::Member(value.into())),
        };
        ExampleAction::SetProperty(property.id.clone(), next)
    }
}
