use super::*;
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
    pane: &Pane,
    index: usize,
    selected: bool,
    list: bool,
    i18n: I18n,
) -> View<'static> {
    let note = &state.board.notes[index];
    let face = card_face(state, pane, index, selected, list, i18n);
    let mut area = mouse_area(face)
        .on_press(send(Action::Select(index)))
        .interaction(mouse::Interaction::Pointer);
    if cfg!(not(target_arch = "wasm32")) && note.folder == Folder::Board {
        area = area.on_double_click(send(Action::Float(index)));
    }
    let card = container(area).width(Length::Fill).height(if list { 84 } else { 170 });
    with_card_menu(card.into(), state, pane, index, i18n)
}

pub(super) fn with_card_menu(
    card: View<'static>,
    state: &State,
    pane: &Pane,
    index: usize,
    i18n: I18n,
) -> View<'static> {
    let card = if pane.batch.active {
        let hit = mouse_area(Space::new().width(Length::Fill).height(Length::Fill))
            .on_press(batch(BatchCommand::Toggle(index)))
            .interaction(mouse::Interaction::Pointer);
        stack![card, hit].into()
    } else {
        card
    };
    note_batch::menu(
        card,
        pane.card_menu.filter(|(target, _)| *target == index).map(|(_, point)| point),
        move |point| send(Action::CardMenu(Some((index, point)))),
        send(Action::CardMenu(None)),
        i18n,
        batch,
        || actions(state, pane, (!pane.batch.active).then_some(index)),
    )
}

pub(super) fn card_face(
    state: &State,
    pane: &Pane,
    index: usize,
    selected: bool,
    list: bool,
    i18n: I18n,
) -> View<'static> {
    let note = &state.board.notes[index];
    let selected = if pane.batch.active { pane.batch.selected.contains(&index) } else { selected };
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
    let check = pane.batch.active.then(|| {
        icon(if selected { Icon::CheckSquare } else { Icon::Square })
            .style(|_, _| svg::Style { color: Some(INK) })
    });
    let footer = row![check, pin, progress, reminder, Space::new().width(Length::Fill), time]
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
    toolbar: &'a markdown::Toolbar,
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
            let page = note_content(state, toolbar, index, editor, window, i18n);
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
    let content = note_content(state, toolbar, index, editor, window, i18n);
    let page = paper::sheet(&state.board.notes[index], false, content);
    if shape == Shape::Bookmark {
        return container(container(page).max_height(175)).center(Length::Fill).into();
    }
    container(page).max_height(if window.is_some() { f32::INFINITY } else { 440.0 }).into()
}

fn note_content<'a>(
    state: &State,
    toolbar: &'a markdown::Toolbar,
    index: usize,
    editor: Option<&'a text_editor::Content>,
    window: Option<window::Id>,
    i18n: I18n,
) -> View<'a> {
    let note = &state.board.notes[index];
    let ink = paper::ink(note.ink);
    let content: View<'a> = if let Some(editor) = editor {
        let id = window.map(windows::editor_id).unwrap_or_else(|| EDITOR.to_owned());
        let field = markdown::Target::Sticky(window)
            .editor(editor, index, &iced::Theme::Light, id.into())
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
        let target = markdown::Target::Sticky(window);
        let field = target.with_context_menu(field, toolbar, i18n, editor, index);
        crate::app::components::markdown_editor::selection_bar(
            field,
            toolbar.selection_anchor,
            false,
            || markdown::format_bar(toolbar, target, i18n),
            move |point| send(Action::Format(window, markdown::Command::SelectionBar(point))),
        )
    } else {
        let (body, _) = rendered(state, index, usize::MAX, i18n);
        let preview = scroll(body);
        if note.folder == Folder::Trash {
            return preview;
        }
        let edit = window.map_or(Action::Preview, Action::WindowPreview);
        mouse_area(container(preview).width(Length::Fill)).on_double_click(send(edit)).into()
    };
    content
}
