use crate::{
    card_style::is_dark_theme,
    tools::tool_parse::{tool_output_text, tool_result_data},
};
use desktop_assets::assets::Icon;
use iced::{Color, Theme};
use serde_json::Value;

#[derive(Clone, Debug)]
pub struct ThreadRow {
    pub id: String,
    pub title: Option<String>,
    pub state: String,
    pub detail: Option<String>,
}

fn field<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value.get(key)?.as_str().map(str::trim).filter(|s| !s.is_empty())
}

pub fn merge(rows: &mut Vec<ThreadRow>, mut next: ThreadRow) {
    if let Some(old) = rows.iter_mut().find(|r| r.id == next.id) {
        if next.title.is_none() {
            next.title = old.title.take();
        }
        *old = next;
    } else {
        rows.push(next);
    }
}

pub fn collect(rows: &mut Vec<ThreadRow>, name: &str, value: &Value) {
    if !matches!(name, "create_thread" | "send_message_to_thread" | "wait_threads") {
        return;
    }
    let parsed;
    let output = if let Some(data) =
        tool_result_data(value).filter(|v| v.get("thread_id").is_some() || v.get("tasks").is_some())
    {
        data
    } else {
        let Some(value) =
            tool_output_text(value).and_then(|s| serde_json::from_str::<Value>(&s).ok())
        else {
            return;
        };
        parsed = value;
        &parsed
    };
    let tasks = if name == "wait_threads" {
        let Some(tasks) = output["tasks"].as_array() else { return };
        tasks.as_slice()
    } else {
        std::slice::from_ref(output)
    };
    for task in tasks {
        let (Some(id), Some(state)) = (field(task, "thread_id"), field(task, "state")) else {
            continue;
        };
        let detail = match state {
            "failed" | "blocked" => field(task, "error").map(|error| {
                serde_json::from_str::<Value>(error)
                    .ok()
                    .and_then(|v| field(&v, "message").map(str::to_owned))
                    .unwrap_or_else(|| error.to_owned())
            }),
            _ => field(task, "summary").map(str::to_owned),
        };
        merge(
            rows,
            ThreadRow {
                id: id.to_owned(),
                title: field(task, "title").map(str::to_owned),
                state: state.to_owned(),
                detail,
            },
        );
    }
}

pub fn status(state: &str, theme: &Theme) -> (Icon, &'static str, Color) {
    let dark = is_dark_theme(theme);
    let muted = theme.palette().text.scale_alpha(0.72);
    match state {
        "succeeded" => (
            Icon::CheckCircle,
            "成功",
            if dark { Color::from_rgb8(65, 209, 135) } else { Color::from_rgb8(12, 121, 66) },
        ),
        "failed" => (
            Icon::XCircle,
            "失败",
            if dark { Color::from_rgb8(255, 112, 105) } else { Color::from_rgb8(186, 39, 37) },
        ),
        "blocked" => (
            Icon::PauseCircle,
            "已阻塞",
            if dark { Color::from_rgb8(246, 185, 74) } else { Color::from_rgb8(150, 90, 0) },
        ),
        "running" => (Icon::CircleHalf, "运行中", theme.palette().primary),
        "queued" => (Icon::Clock, "排队中", muted),
        "cancelled" => (Icon::XCircle, "已取消", muted),
        _ => (Icon::QuestionCircle, "状态未知", muted),
    }
}

pub(crate) fn inline_summary(
    i18n: desktop_i18n::I18n,
    name: &str,
    value: &Value,
) -> Option<String> {
    let mut rows = Vec::new();
    collect(&mut rows, name, value);
    if name == "create_thread" {
        return rows.pop()?.title;
    }
    let mut counts = Vec::<(&str, usize)>::new();
    for task in &rows {
        if let Some((_, n)) = counts.iter_mut().find(|(s, _)| *s == task.state.as_str()) {
            *n += 1;
        } else {
            counts.push((&task.state, 1));
        }
    }
    (!counts.is_empty()).then(|| {
        counts
            .into_iter()
            .map(|(state, n)| {
                let (_, label, _) = status(state, &Theme::Light);
                format!("{} {n}", i18n.__(label))
            })
            .collect::<Vec<_>>()
            .join(" · ")
    })
}
