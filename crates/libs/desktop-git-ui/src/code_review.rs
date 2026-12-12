use desktop_ui_controls::system_settings_common::primary_action_btn_style;
use iced::widget::{button, column, container, row, scrollable, text};
use iced::{Background, Color, Element, Length};
#[derive(Debug, Clone)]
pub enum ReviewMessage { Refresh, ToggleExpandFile(String) }
pub fn build_code_review_view_from_diff(
    locale: config_ui::DesktopLocale,
    expanded_files: &std::collections::HashSet<String>,
    files: Vec<String>,
    patches: std::collections::HashMap<String, String>,
) -> Element<'static, ReviewMessage> {
    let refresh = button(text(desktop_i18n::I18n::new(locale).__("刷新")))
        .style(primary_action_btn_style)
        .on_press(ReviewMessage::Refresh);

    let header = row![text("Git Diff"), refresh].spacing(10);

    let mut list = column![header].spacing(10);
    if files.is_empty() {
        list = list.push(text(desktop_i18n::I18n::new(locale).__("无变更")));
        return scrollable(container(list).width(Length::Fill)).into();
    }

    for file in files {
        let expanded = expanded_files.contains(&file);
        let arrow = if expanded { "▼" } else { "▶" };
        let file_header = button(row![text(arrow), text(file.clone())].spacing(8))
            .padding([2, 6])
            .style(primary_action_btn_style)
            .on_press(ReviewMessage::ToggleExpandFile(file.clone()))
            .width(Length::Fill);

        list = list.push(file_header);

        if expanded {
            let patch = patches.get(&file).cloned().unwrap_or_default();
            let body = render_unified_patch(patch);
            list = list.push(container(body).padding([6, 0]));
        }
    }

    scrollable(container(list).width(Length::Fill)).into()
}

fn render_unified_patch(patch: String) -> Element<'static, ReviewMessage> {
    let mut col = column![];
    for line in patch.lines() {
        col = col.push(render_unified_line(line.to_string()));
    }
    container(col).width(Length::Fill).into()
}

#[cfg(test)]
pub(crate) fn render_unified_patch_for_test(patch: String) -> Element<'static, ReviewMessage> {
    render_unified_patch(patch)
}

pub(crate) fn render_unified_line(line: String) -> Element<'static, ReviewMessage> {
    let (bg, fg) = unified_style_for_line(&line);
    let is_add = line.starts_with('+') && !line.starts_with("+++");
    let is_del = line.starts_with('-') && !line.starts_with("---");
    let border_color = if is_add {
        Color::from_rgb8(0x2E, 0xA0, 0x43)
    } else if is_del {
        Color::from_rgb8(0xF8, 0x51, 0x49)
    } else {
        Color::from_rgb8(0x30, 0x36, 0x3D)
    };
    let border_width = if is_add || is_del { 1.0 } else { 0.0 };
    let t = text(line).color(fg);
    container(t)
        .width(Length::Fill)
        .padding([2, 6])
        .style(move |_| iced::widget::container::Style {
            text_color: None,
            background: Some(Background::Color(bg)),
            border: iced::Border { radius: 0.0.into(), width: border_width, color: border_color },
            shadow: iced::Shadow::default(),
            snap: false,
        })
        .into()
}

pub(crate) fn unified_style_for_line(line: &str) -> (Color, Color) {
    let bg_default = Color::from_rgb8(0x0D, 0x11, 0x17);
    let fg_default = Color::from_rgb8(0xC9, 0xD1, 0xD9);

    if line.starts_with("diff --git ")
        || line.starts_with("index ")
        || line.starts_with("--- ")
        || line.starts_with("+++ ")
    {
        return (Color::from_rgb8(0x0D, 0x11, 0x17), Color::from_rgb8(0xC9, 0xD1, 0xD9));
    }
    if line.starts_with("@@") {
        return (Color::from_rgb8(0x17, 0x1B, 0x22), Color::from_rgb8(0x79, 0xC0, 0xFF));
    }
    if line.starts_with('+') && !line.starts_with("+++") {
        return (Color::from_rgb8(0x10, 0x3B, 0x1A), Color::from_rgb8(0xC0, 0xF2, 0xD0));
    }
    if line.starts_with('-') && !line.starts_with("---") {
        return (Color::from_rgb8(0x4C, 0x1F, 0x1F), Color::from_rgb8(0xFF, 0xC2, 0xC2));
    }
    (bg_default, fg_default)
}
