use super::*;
use desktop_ui_controls::overlays::PointBelowOverlay;
use desktop_ui_controls::system_settings_common::select::menu_card_style;
use iced::Point;
use iced::widget::mouse_area;

pub(super) fn is_open(state: &Editor) -> bool {
    state.table.context.is_some() && state.table.panel.is_none() && state.confirmation.is_none()
}

fn item(kind: Icon, label: &'static str, action: Option<Action>, branch: bool) -> View<'static> {
    let mut line =
        row![icon(kind, false), text(label).size(13)].spacing(9).align_y(Alignment::Center);
    if branch {
        line = line.push(Space::new().width(Length::Fill)).push(icon(Icon::ChevronRight, false));
    }
    button(line)
        .width(Length::Fill)
        .padding([6, 9])
        .style(|theme, status| quiet(theme, status, false))
        .on_press_maybe(action.map(send))
        .into()
}

fn submenu(
    sheet: &Sheet,
    state: &Editor,
    insert_count: u16,
    i18n: I18n,
    menu: CellMenu,
    compact: bool,
) -> View<'static> {
    use SheetEdit::*;
    let command =
        |label, edit| item(Icon::Table, i18n.__(label), Some(Action::Structure(edit)), false);
    let rows = state.table.rows(sheet);
    let selected = state.table.selected_rows(&rows, state.cell);
    let body = match menu {
        CellMenu::Delete => iced::widget::column![
            command("右侧单元格左移", ShiftLeft),
            command("下方单元格上移", ShiftUp),
            rule::horizontal(1),
            command("整行", DeleteRows),
            command("整列", DeleteColumns),
            item(
                Icon::Trash,
                i18n.__("删除选区内的空行"),
                rows[selected]
                    .iter()
                    .any(|&r| sheet.row_is_empty(r))
                    .then_some(Action::Structure(DeleteEmptyRows)),
                false
            ),
        ],
        CellMenu::Insert => {
            let row_limit = Sheet::MAX_ROWS - sheet.rows;
            let col_limit = Sheet::MAX_COLUMNS - sheet.columns;
            let limit = row_limit.max(col_limit);
            let n = insert_count.clamp(1, limit.max(1));
            let step = |kind, value: Option<u16>| {
                button(container(icon(kind, false)).center(24))
                    .padding(0)
                    .style(|theme, status| quiet(theme, status, false))
                    .on_press_maybe(value.map(|v| send(Action::InsertCount(v))))
            };
            let count = row![
                text(i18n.__("插入数量")).size(13),
                Space::new().width(Length::Fill),
                step(Icon::Dash, (n > 1).then_some(n - 1)),
                container(text(n.to_string()).size(13)).center_x(30),
                step(Icon::Plus, (n < limit).then_some(n + 1)),
            ]
            .align_y(Alignment::Center);
            let insert = |label, edit, allowed: bool| {
                item(Icon::Plus, i18n.__(label), allowed.then_some(Action::Structure(edit)), false)
            };
            let affected = &rows[selected.clone()];
            let span = state.table.selection(state.cell).columns;
            let height = affected.len();
            let right = sheet.cells.keys().all(|&k| {
                let c = k % Sheet::MAX_COLUMNS;
                c < *span.start()
                    || c as usize + span.clone().count() < Sheet::MAX_COLUMNS as usize
                    || !affected.contains(&(k / Sheet::MAX_COLUMNS))
            });
            let start = selected.start;
            let down = rows.iter().enumerate().skip(start).all(|(i, &r)| {
                i + height < rows.len() + row_limit as usize
                    || span
                        .clone()
                        .all(|c| !sheet.cells.contains_key(&(r * Sheet::MAX_COLUMNS + c)))
            });
            iced::widget::column![
                insert("插入单元格并右移", ShiftRight, right),
                insert("插入单元格并下移", ShiftDown, down),
                rule::horizontal(1),
                container(count).padding([0, 9]),
                insert("在上方插入行", RowsAbove(n), n <= row_limit),
                insert("在下方插入行", RowsBelow(n), n <= row_limit),
                insert("在左侧插入列", ColumnsLeft(n), n <= col_limit),
                insert("在右侧插入列", ColumnsRight(n), n <= col_limit),
            ]
        }
        CellMenu::Main => return Space::new().into(),
    };
    let body = if compact {
        iced::widget::column![
            item(
                Icon::ChevronLeft,
                i18n.__("返回"),
                Some(Action::CellMenu(Some(CellMenu::Main))),
                false
            ),
            rule::horizontal(1),
            body.spacing(2)
        ]
    } else {
        body
    };
    container(body.spacing(2)).width(232).padding(6).style(menu_card_style).into()
}

fn panel(
    sheet: &Sheet,
    state: &Editor,
    insert_count: u16,
    i18n: I18n,
    point: Point,
    menu: CellMenu,
    width: f32,
) -> View<'static> {
    let compact = width < 478.0;
    if compact && menu != CellMenu::Main {
        return submenu(sheet, state, insert_count, i18n, menu, true);
    }
    let clipboard = row![
        tool(Icon::Copy, i18n.__("复制显示值"), Action::CopyCells, false),
        tool(Icon::Code, i18n.__("复制原始内容"), Action::CopySource, false),
        tool(Icon::Scissors, i18n.__("剪切"), Action::CutCells, false),
        tool(Icon::Clipboard, i18n.__("粘贴"), Action::ReadCells(false), false),
        tool(Icon::Table, i18n.__("转置粘贴"), Action::ReadCells(true), false),
    ]
    .spacing(4);
    let branch = |kind, label, next| {
        let action = Action::CellMenu(Some(next));
        let trigger = mouse_area(item(kind, i18n.__(label), Some(action.clone()), true));
        if compact { trigger } else { trigger.on_enter(send(action)) }
    };
    let main = iced::widget::column![
        tools(sheet, state, i18n),
        rule::horizontal(1),
        clipboard,
        rule::horizontal(1),
        branch(Icon::Trash, "删除", CellMenu::Delete),
        branch(Icon::Plus, "插入", CellMenu::Insert),
        mouse_area(item(Icon::Eraser, i18n.__("清空内容"), Some(Action::ClearCells), false))
            .on_enter(send(Action::CellMenu(Some(CellMenu::Main)))),
    ]
    .extend(desktop_ui_controls::text_editor_context_menu::NoteTarget::ALL.map(|target| {
        item(Icon::Plus, target.label(i18n), Some(Action::AddCellsToNote(target)), false)
    }))
    .spacing(4);
    let card = container(main).width(246).padding(7).style(menu_card_style);
    let x = if point.x + 478.0 > width && point.x >= 232.0 { -232.0 } else { 246.0 };
    let y = if menu == CellMenu::Delete { 84.0 } else { 116.0 };
    PointBelowOverlay::new(card, submenu(sheet, state, insert_count, i18n, menu, false))
        .anchor(Point::new(x, y))
        .within_window()
        .show(menu != CellMenu::Main)
        .into()
}

pub(super) fn wrap(
    grid: View<'static>,
    sheet: &Sheet,
    state: &Editor,
    insert_count: u16,
    i18n: I18n,
    width: f32,
) -> View<'static> {
    let context = state.table.context.filter(|_| is_open(state));
    let (anchor, content) = match context {
        Some((point, menu)) => (point, panel(sheet, state, insert_count, i18n, point, menu, width)),
        None => (Point::ORIGIN, Space::new().into()),
    };
    PointBelowOverlay::new(grid, content)
        .show(context.is_some())
        .global_anchor(anchor)
        .within_window()
        .context_menu()
        .on_close(send(Action::CellMenu(None)))
        .into()
}
