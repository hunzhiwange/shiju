use super::I18n;
pub fn comment_range(i18n: I18n, start: usize, end: usize, old: bool) -> String {
    let side = i18n.__(if old { "旧行" } else { "新行" });
    if start == end {
        i18n.format("正在评论 %s %u", &[side.into(), (start + 1).into()])
    } else {
        i18n.format("正在评论 %s %u-%u", &[side.into(), (start + 1).into(), (end + 1).into()])
    }
    .expect("valid comment range")
}

pub fn remote_error(raw: String) -> super::workflow::Feedback {
    use super::workflow::Feedback;

    let body = raw
        .strip_prefix("gateway request failed: 400 ")
        .and_then(|error| error.find('{').map(|start| &error[start..]))
        .and_then(|json| serde_json::from_str::<serde_json::Value>(json).ok());
    let reason = body.as_ref().and_then(|value| value["error"].as_str()).unwrap_or(&raw);
    match reason {
        "本地与远端分支已分叉，无法快进拉取，请先处理分叉" => {
            "当前网关只支持快进拉取，请更新网关或手动合并上游分支".into()
        }
        "远端有新提交，请先拉取再推送" => "远端有新提交，请先拉取再推送".into(),
        "拉取存在合并冲突，请手动合并远端分支" => {
            "拉取存在合并冲突，请手动合并远端分支".into()
        }
        _ => match reason.strip_prefix("拉取存在合并冲突，请手动合并远端分支。冲突示例：")
        {
            Some(paths) => Feedback::new("请手动合并上游分支。冲突文件包括 %s", vec![paths.into()]),
            None => reason.to_owned().into(),
        },
    }
}
