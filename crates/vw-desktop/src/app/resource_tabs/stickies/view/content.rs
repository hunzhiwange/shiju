use super::*;
use desktop_navigation::components::top_bar::widgets::{menu_container, menu_item_btn_with_action};
use desktop_ui_controls::overlays::PointBelowOverlay;
use desktop_ui_controls::right_click_area::RightClickArea;
use iced::widget::{column, mouse_area};

fn rendered(
    state: &State,
    index: usize,
    limit: usize,
    i18n: I18n,
) -> (View<'static>, (usize, usize)) {
    let note = &state.board.notes[index];
    let doc = state.document(index);
    let body = markdown::rendered(
        doc,
        paper::ink(note.ink),
        false,
        limit,
        i18n.__("空白便签"),
        |task| (note.folder != Folder::Trash).then(|| send(Action::ToggleTask(index, task))),
        |id| {
            let file = note.attachments.iter().find(|file| file.id == id)?;
            Some((state.files.picture(index, file, file_message), file.name.clone()))
        },
        i18n,
        move |selected| file_message(note_files::Action::Copy(index, selected)),
    );
    (body, doc.progress())
}

fn badge(icon_kind: Icon, label: String) -> View<'static> {
    let glyph = icon(icon_kind).width(12).height(12).style(|_, _| svg::Style { color: Some(INK) });
    container(row![glyph, text(label).size(11).color(INK)].spacing(4).align_y(Alignment::Center))
        .style(|_| container::Style {
            background: Some(Color::BLACK.scale_alpha(0.07).into()),
            border: Border { radius: 8.0.into(), ..Default::default() },
            ..Default::default()
        })
        .padding([2, 6])
        .into()
}

pub(super) fn card(
    state: &State,
    index: usize,
    selected: bool,
    list: bool,
    i18n: I18n,
) -> View<'static> {
    let note = &state.board.notes[index];
    let face = card_face(state, index, selected, list, i18n);
    let mut area = mouse_area(face)
        .on_press(send(Action::Select(index)))
        .interaction(mouse::Interaction::Pointer);
    if cfg!(not(target_arch = "wasm32")) && note.folder == Folder::Board {
        area = area.on_double_click(send(Action::Float(index)));
    }
    let card = container(area).width(Length::Fill).height(if list { 84 } else { 170 });
    with_card_menu(card.into(), state, index, i18n)
}

pub(super) fn with_card_menu(
    card: View<'static>,
    state: &State,
    index: usize,
    i18n: I18n,
) -> View<'static> {
    let card: View<'static> = RightClickArea::new(
        card,
        Box::new(move |point| send(Action::CardMenu(Some((index, point))))),
    )
    .into();
    let Some((_, point)) = state.card_menu.filter(|(target, _)| *target == index) else {
        return card;
    };
    let entry = |label: &'static str, folder| {
        menu_item_btn_with_action(
            i18n.__(label),
            None,
            Some(send(Action::MoveFromCard(index, folder))),
            std::convert::identity,
        )
    };
    let folder = state.board.notes[index].folder;
    let items = column![match folder {
        Folder::Board => entry("归档", Folder::Archive),
        Folder::Archive => entry("取消归档", Folder::Board),
        Folder::Trash => entry("恢复", Folder::Board),
    }];
    let items = items.push((folder != Folder::Trash).then(|| entry("移到回收站", Folder::Trash)));
    PointBelowOverlay::new(card, menu_container(items.into()))
        .anchor(point)
        .within_window()
        .on_close(send(Action::CardMenu(None)))
        .close_on_target_click(true)
        .capture_keyboard()
        .show(true)
        .into()
}

pub(super) fn card_face(
    state: &State,
    index: usize,
    selected: bool,
    list: bool,
    i18n: I18n,
) -> View<'static> {
    let note = &state.board.notes[index];
    let (preview, (done, total)) = rendered(state, index, if list { 2 } else { 5 }, i18n);
    let pin = note.pinned.then(|| {
        icon(Icon::PinAngleFill)
            .style(|_, _| svg::Style { color: Some(Color::from_rgb8(183, 39, 31)) })
    });
    let progress = (total > 0).then(|| badge(Icon::ListTask, format!("{done}/{total}")));
    let reminder = note
        .reminder
        .and_then(DateTime::from_timestamp_millis)
        .map(|time| badge(Icon::Clock, time.with_timezone(&Local).format("%H:%M").to_string()));
    let time = text(timestamp(note, true)).size(11).color(INK.scale_alpha(0.74));
    let footer = row![pin, progress, reminder, Space::new().width(Length::Fill), time]
        .spacing(4)
        .align_y(Alignment::Center)
        .height(18);
    let content = column![container(preview).clip(true).height(Length::Fill), footer].spacing(5);
    if list {
        container(content)
            .width(Length::Fill)
            .height(Length::Fill)
            .padding([9, 13])
            .style({
                let color = paper_color(note.paper);
                move |_| container::Style {
                    background: Some(color.into()),
                    border: Border {
                        color: Color::from_rgb8(13, 121, 243),
                        width: if selected { 2.0 } else { 0.0 },
                        radius: 5.0.into(),
                    },
                    ..Default::default()
                }
            })
            .into()
    } else {
        let face = paper::sheet(note, selected, content);
        match note.shape {
            Shape::Round => container(container(face).width(166)).center(Length::Fill).into(),
            Shape::Bookmark => container(container(face).height(116)).center(Length::Fill).into(),
            _ => face,
        }
    }
}

pub(super) fn sheet<'a>(
    state: &'a State,
    index: usize,
    editor: Option<&'a text_editor::Content>,
    window: Option<window::Id>,
    i18n: I18n,
) -> View<'a> {
    let shape = state.board.notes[index].shape;
    if shape == Shape::Round {
        return responsive(move |size| {
            let side = size.width.min(size.height).max(1.0);
            let inset = side * 0.16 + 4.0;
            let page = note_content(state, index, editor, window, i18n);
            container(
                container(paper::surface(&state.board.notes[index], false, page, [inset, inset]))
                    .width(side)
                    .height(side),
            )
            .center(Length::Fill)
            .into()
        })
        .into();
    }
    let content = note_content(state, index, editor, window, i18n);
    let page = paper::sheet(&state.board.notes[index], false, content);
    if shape == Shape::Bookmark {
        return container(container(page).max_height(175)).center(Length::Fill).into();
    }
    container(page).max_height(if window.is_some() { f32::INFINITY } else { 440.0 }).into()
}

fn note_content<'a>(
    state: &State,
    index: usize,
    editor: Option<&'a text_editor::Content>,
    window: Option<window::Id>,
    i18n: I18n,
) -> View<'a> {
    let note = &state.board.notes[index];
    let ink = paper::ink(note.ink);
    let content: View<'a> = if let Some(editor) = editor {
        let field = markdown::Target::Sticky(window)
            .editor(editor, index)
            .placeholder(i18n.__("写点什么…"))
            .height(Length::Fill)
            .padding(0)
            .size(16)
            .style(move |theme, status| {
                let mut style = settings_text_editor_style(theme, status);
                style.background = Background::Color(Color::TRANSPARENT);
                style.border = Border::default();
                style.value = ink;
                style.selection = Color::from_rgba8(28, 109, 224, 0.27);
                style.placeholder = ink.scale_alpha(0.64);
                style
            });
        let field = field.id(window.map(windows::editor_id).unwrap_or_else(|| EDITOR.to_owned()));
        let toolbar = window.and_then(|id| state.windows.get(&id)).map_or(&state.toolbar, |w| &w.toolbar);
        markdown::Target::Sticky(window).with_context_menu(field, toolbar, i18n, editor, index)
    } else {
        let (body, _) = rendered(state, index, usize::MAX, i18n);
        let preview = scroll(body);
        if note.folder == Folder::Trash {
            return preview;
        }
        let edit = window.map_or(Action::Preview, Action::WindowPreview);
        mouse_area(container(preview).width(Length::Fill))
            .on_double_click(send(edit))
            .into()
    };
    content
}
