use super::shortcuts::Shortcuts;
use super::*;
use crate::app::components::system_settings_common::SETTINGS_CONTROL_HEIGHT;
use iced::alignment::Horizontal;
use iced::theme::palette::mix;
use iced::widget::{canvas, column};

mod selection;

const INDEX: f32 = 44.0;
const HEIGHT: f32 = 30.0;

pub(super) fn tools(sheet: &Sheet, state: &Editor, i18n: I18n) -> View<'static> {
    let empty = Cell::default();
    let cell = sheet.cells.get(&state.cell).unwrap_or(&empty);
    let color = cell.text_color;
    let swatch =
        container(Space::new()).width(16).height(3).style(move |theme: &Theme| container::Style {
            background: Some(
                color.map_or(theme.palette().text, |[r, g, b]| Color::from_rgb8(r, g, b)).into(),
            ),
            border: Border { radius: 1.0.into(), ..Default::default() },
            ..Default::default()
        });
    let text_color = button(container(column![icon(Icon::Type, false), swatch]).center(30))
        .padding(0)
        .style(|theme, status| quiet(theme, status, false))
        .on_press(send(Action::ShowTextColor(panels::initial_text(color))));
    row![
        tool(Icon::TypeBold, i18n.__("加粗"), Action::Bold, cell.bold),
        tool(Icon::TypeItalic, i18n.__("斜体"), Action::Italic, cell.italic),
        resource_tooltip(text_color, i18n.__("文字颜色"), None),
        tool(
            Icon::PaintBucket,
            i18n.__("单元格底色"),
            Action::ShowColor(panels::initial(cell.fill)),
            cell.fill != Fill::None
        ),
        Space::new().width(5),
        tool(
            Icon::TextLeft,
            i18n.__("左对齐"),
            Action::Align(Align::Left),
            cell.align == Align::Left
        ),
        tool(
            Icon::TextCenter,
            i18n.__("居中对齐"),
            Action::Align(Align::Center),
            cell.align == Align::Center
        ),
        tool(
            Icon::TextRight,
            i18n.__("右对齐"),
            Action::Align(Align::Right),
            cell.align == Align::Right
        ),
    ]
    .spacing(2)
    .align_y(Alignment::Center)
    .into()
}

fn heading(label: String, width: f32, height: f32, marked: bool) -> View<'static> {
    container(text(label).size(12).font(if marked { weight() } else { Font::DEFAULT }))
        .center_x(width)
        .center_y(height)
        .style(move |theme: &Theme| container::Style {
            background: Some(
                if marked {
                    mix(theme.palette().background, accent(theme), 0.12)
                } else {
                    theme.extended_palette().background.weak.color
                }
                .into(),
            ),
            text_color: Some(if marked {
                accent(theme)
            } else {
                theme.palette().text.scale_alpha(0.68)
            }),
            ..Default::default()
        })
        .into()
}

fn fill_color(theme: &Theme, fill: Fill) -> Color {
    let tint = match fill {
        Fill::None => return theme.palette().background,
        Fill::Custom([r, g, b]) => return Color::from_rgb8(r, g, b),
        Fill::Yellow => Color::from_rgb8(250, 198, 53),
        Fill::Green => Color::from_rgb8(93, 193, 117),
        Fill::Blue => Color::from_rgb8(89, 160, 247),
    };
    mix(
        theme.palette().background,
        tint,
        if theme.extended_palette().is_dark { 0.09 } else { 0.30 },
    )
}

fn ink(theme: &Theme, bg: Color, custom: Option<[u8; 3]>) -> Color {
    if let Some([r, g, b]) = custom {
        return Color::from_rgb8(r, g, b);
    }
    let foreground = theme.palette().text;
    if foreground.relative_contrast(bg) >= 4.5 {
        foreground
    } else if Color::BLACK.relative_contrast(bg) > Color::WHITE.relative_contrast(bg) {
        Color::BLACK
    } else {
        Color::WHITE
    }
}

fn cell_view(
    state: &Editor,
    sheet: &Sheet,
    key: u16,
    cell: &Cell,
    width: f32,
    in_selection: bool,
    next: Option<u16>,
    readonly: bool,
) -> View<'static> {
    let table = &state.table;
    let height = row_height(table, key / Sheet::MAX_COLUMNS);
    let active = state.cell == key;
    let font = Font {
        weight: if cell.bold { font::Weight::Bold } else { font::Weight::Normal },
        style: if cell.italic { font::Style::Italic } else { font::Style::Normal },
        ..Font::DEFAULT
    };
    let align = match cell.align {
        Align::Left => Horizontal::Left,
        Align::Center => Horizontal::Center,
        Align::Right => Horizontal::Right,
    };
    let fill = cell.fill;
    let text_color = cell.text_color;
    let calculated = cell.value.starts_with('=') || table.results.contains_key(&key);
    let selected = active && table.range_end.is_none();
    if !readonly && selected && !calculated {
        let input = settings_text_input("", &cell.value)
            .id(state.id(CELL_INPUT))
            .font(font)
            .align_x(align)
            .padding([4, 8])
            .on_input(|value| send(Action::CellValue(value)))
            .on_submit_maybe(next.map(|key| send(Action::SelectCell(key))))
            .style(move |theme, status| {
                let mut style = settings_text_input_style(theme, status);
                style.value = ink(theme, fill_color(theme, fill), text_color);
                style.background = Color::TRANSPARENT.into();
                style.border = Border::default();
                style
            });
        return container(input)
            .width(width)
            .center_y(height)
            .style(move |theme: &Theme| container::Style {
                background: Some(fill_color(theme, fill).into()),
                border: Border { width: 2.0, color: accent(theme), radius: 2.0.into() },
                ..Default::default()
            })
            .into();
    }
    let label = text(
        table
            .display(sheet, key)
            .chars()
            .take(128 * (usize::from(table.extra_lines) + 1))
            .collect::<String>(),
    )
    .size(SETTINGS_CONTROL_TEXT_SIZE)
    .font(font)
    .width(Length::Fill)
    .align_x(align)
    .wrapping(if height > HEIGHT { text::Wrapping::WordOrGlyph } else { text::Wrapping::None });
    button(container(label).center_y(Length::Fill))
        .padding([0, 8])
        .clip(true)
        .width(width)
        .height(height)
        .on_press(send(Action::SelectCell(key)))
        .style(move |theme: &Theme, status| {
            let mut style = quiet(theme, status, false);
            let base = fill_color(theme, fill);
            let bg = match status {
                _ if active => base,
                _ if in_selection => mix(base, accent(theme), 0.14),
                button::Status::Hovered => mix(base, accent(theme), 0.08),
                button::Status::Pressed => mix(base, accent(theme), 0.14),
                _ => base,
            };
            style.background = Some(bg.into());
            style.text_color = ink(theme, bg, text_color);
            style.border = if selected {
                Border { width: 2.0, color: accent(theme), radius: 2.0.into() }
            } else {
                Border::default()
            };
            style
        })
        .into()
}

fn row_height(table: &Table, row: u16) -> f32 {
    HEIGHT
        + if row == 0 && !table.scroll_header { 0.0 } else { f32::from(table.extra_lines) * 20.0 }
}

fn letter(column: u16) -> char {
    char::from(b'A' + column as u8)
}

fn compact_number(n: f64) -> String {
    if !n.is_finite() {
        return "—".into();
    }
    if n == 0.0 {
        return "0".into();
    }
    if !(1e-6..1e12).contains(&n.abs()) {
        return format!("{n:.6e}");
    }
    format!("{n:.12}").trim_end_matches('0').trim_end_matches('.').to_owned()
}

fn statistics(stats: table::Stats, i18n: I18n) -> View<'static> {
    let metric = |label, value: String| text(format!("{}={value}", i18n.__(label))).size(13);
    row![
        metric("平均值", stats.average().map(compact_number).unwrap_or_else(|| "—".into())),
        metric("计数", stats.count.to_string()),
        metric("求和", compact_number(stats.sum)),
    ]
    .spacing(16)
    .wrap()
    .vertical_spacing(4)
    .into()
}

pub(super) fn grid(
    sheet: &Sheet,
    state: &Editor,
    i18n: I18n,
    width: f32,
    readonly: bool,
) -> View<'static> {
    let key = state.cell;
    let table = &state.table;
    let active_row = key / Sheet::MAX_COLUMNS;
    let active_column = key % Sheet::MAX_COLUMNS;
    let selection = table.selection(key);
    let multiple = table.range_end.is_some();
    let address = if multiple {
        format!(
            "{}{}:{}{}",
            letter(*selection.columns.start()),
            selection.rows.start() + 1,
            letter(*selection.columns.end()),
            selection.rows.end() + 1
        )
    } else {
        format!("{}{}", letter(active_column), active_row + 1)
    };
    let empty = Cell::default();
    let value = &sheet.cells.get(&key).unwrap_or(&empty).value;
    let rows = table.rows(sheet);
    let chosen = table.selected_rows(&rows, key);
    let next = rows
        .windows(2)
        .find(|pair| pair[0] == active_row)
        .map(|pair| pair[1] * Sheet::MAX_COLUMNS + active_column);
    let calculate = if table.failed {
        Some(tool(Icon::ArrowRepeat, i18n.__("公式计算失败，点击重试"), Action::Recalculate, false))
    } else if table.pending {
        Some(container(text("…").size(14).style(settings_muted_text_style)).center(30).into())
    } else if !table.results.is_empty() {
        Some(tool(Icon::ArrowRepeat, i18n.__("重新计算公式"), Action::Recalculate, false))
    } else {
        None
    };
    let bar =
        row![
            container(text(address).size(13).style(settings_muted_text_style))
                .center_x(if multiple { 96 } else { 68 }),
            container(rule::vertical(1)).height(18),
            container(
                text("fx")
                    .font(Font { style: font::Style::Italic, ..Font::DEFAULT })
                    .size(14)
                    .style(settings_muted_text_style)
            )
            .center_x(32),
            settings_text_input(i18n.__("输入内容或以 = 开始的公式"), value)
                .id(state.id(FORMULA))
                .on_input(|value| send(Action::FormulaValue(value)))
                .on_submit_maybe(next.map(|key| send(Action::SelectCell(key))))
                .style(|theme, status| {
                    let mut style = settings_text_input_style(theme, status);
                    style.background = Color::TRANSPARENT.into();
                    style.border = Border::default();
                    style
                }),
            calculate,
        ]
        .align_y(Alignment::Center);
    let col_width = ((width - INDEX - 14.0) / 7.0 - 1.0).clamp(120.0, 240.0);
    let filtered = !table.filters.is_empty();
    let corner_filter = if readonly {
        Space::new().into()
    } else {
        tool(Icon::Funnel, i18n.__("按内容筛选"), Action::ShowFilter(None), filtered)
    };
    let mut header = row![stack![
        heading(String::new(), INDEX, HEIGHT, false),
        container(corner_filter).center_x(INDEX).center_y(HEIGHT)
    ]]
    .spacing(1);
    for col in 0..sheet.columns {
        let filtered = table.filters.contains_key(&Some(col));
        let filter =
            tool(Icon::Funnel, i18n.__("筛选此列"), Action::ShowFilter(Some(col)), filtered);
        header = header.push(
            stack![
                button(heading(
                    letter(col).to_string(),
                    col_width,
                    HEIGHT,
                    selection.columns.contains(&col) || filtered
                ))
                .padding(0)
                .style(button::text)
                .on_press(send(Action::SelectRange(
                    col,
                    rows.last().copied().unwrap_or(0) * Sheet::MAX_COLUMNS + col
                ))),
                container(if readonly { Space::new().into() } else { filter })
                    .align_right(col_width)
            ]
            .width(col_width)
            .height(HEIGHT),
        );
    }
    let mut fixed = column![header].spacing(1);
    let mut grid = column![].spacing(1);
    let count = rows.len().saturating_sub(1);
    for (position, &r) in rows.iter().enumerate() {
        let marked = chosen.contains(&position);
        let mut line =
            row![heading((r + 1).to_string(), INDEX, row_height(table, r), marked)].spacing(1);
        for col in 0..sheet.columns {
            let index = r * Sheet::MAX_COLUMNS + col;
            line = line.push(cell_view(
                state,
                sheet,
                index,
                sheet.cells.get(&index).unwrap_or(&empty),
                col_width,
                marked && selection.columns.contains(&col),
                next,
                readonly,
            ));
        }
        if r == 0 && !table.scroll_header {
            fixed = fixed.push(line);
        } else {
            grid = grid.push(line);
        }
    }
    let stats = multiple.then(|| {
        statistics(
            table.stats(
                sheet,
                rows[chosen.clone()].iter().flat_map(|&r| {
                    selection.columns.clone().map(move |c| r * Sheet::MAX_COLUMNS + c)
                }),
            ),
            i18n,
        )
    });
    let layer = |items: &[u16], offset: usize, top: f32, height: f32| {
        canvas(selection::Layer {
            rows: items.to_vec(),
            selected: chosen.start.saturating_sub(offset).min(items.len())
                ..chosen.end.saturating_sub(offset).min(items.len()),
            columns: multiple.then(|| selection.columns.clone()),
            top,
            height,
            column_width: col_width,
            anchor: key,
        })
        .width(Length::Fill)
        .height(Length::Fill)
    };
    let pinned = usize::from(!table.scroll_header);
    let body = scrollable(stack![grid, layer(&rows[pinned..], pinned, 0.0, row_height(table, 1))])
        .direction(scrollable::Direction::Vertical(scrollbar()))
        .height(Length::Fill)
        .id(state.id(GRID));
    let fixed = stack![fixed, layer(&rows[..pinned], 0, HEIGHT + 1.0, HEIGHT)]
        .height(HEIGHT + pinned as f32 * (HEIGHT + 1.0));
    let content = container(column![fixed, body].spacing(1))
        .width(7.0 + INDEX + f32::from(sheet.columns) * (col_width + 1.0))
        .height(Length::Fill)
        .style(|theme: &Theme| container::Style {
            background: Some(theme.palette().text.scale_alpha(0.11).into()),
            ..Default::default()
        });
    let grid_scroll = scrollable(
        container(content).padding(Padding::default().right(7).bottom(7)).height(Length::Fill),
    )
    .direction(scrollable::Direction::Horizontal(scrollbar()))
    .id(state.id(GRID_HORIZONTAL))
    .width(Length::Fill)
    .height(Length::Fill);
    if readonly {
        return grid_scroll.into();
    }
    let add = |label: &'static str, action: Action, enabled: bool| {
        button(
            row![icon(Icon::Plus, false), text(i18n.__(label)).size(12)]
                .spacing(4)
                .align_y(Alignment::Center),
        )
        .padding([5, 9])
        .on_press_maybe(enabled.then(|| send(action)))
        .style(|theme, status| quiet(theme, status, false))
    };
    let footer = if filtered {
        row![
            text(format!("{count} / {}", sheet.rows - 1)).size(13),
            button(text(i18n.__("清除筛选")).size(13))
                .padding([5, 9])
                .style(|theme, status| quiet(theme, status, false))
                .on_press(send(Action::ClearFilters))
        ]
    } else {
        row![
            add("添加行", Action::Row, sheet.rows < Sheet::MAX_ROWS),
            add("添加列", Action::Column, sheet.columns < Sheet::MAX_COLUMNS),
        ]
    }
    .align_y(Alignment::Center)
    .spacing(4);
    use crate::app::components::system_settings_common::settings_select;
    let selected_sort = table.sort.map_or(0, |(col, desc)| 1 + 2 * col + u16::from(desc));
    let sort_label = |index: u16, title_limit: usize| {
        let Some(order) = index.checked_sub(1) else { return i18n.__("排序").to_owned() };
        let col = order / 2;
        let letter = letter(col);
        let direction = i18n.__(if order % 2 == 0 { "升序" } else { "降序" });
        let title = table.display(sheet, col).trim();
        if title.is_empty() {
            return format!("{letter} · {direction}");
        }
        let mut chars = title.chars();
        let mut title: String = chars.by_ref().take(title_limit).collect();
        if chars.next().is_some() {
            title.push('…');
        }
        format!("{letter} · {title} · {direction}")
    };
    let sort = settings_select(0..=sheet.columns * 2, Some(selected_sort), |index| {
        send(Action::Sort(index.checked_sub(1).map(|v| (v / 2, v % 2 == 1))))
    })
    .format_labels(|&index| sort_label(index, 20))
    .format_option_tooltips(|&index| sort_label(index, usize::MAX))
    .trigger_label(match table.sort {
        Some((col, desc)) => format!("{} {}", letter(col), if desc { '↓' } else { '↑' }),
        None => i18n.__("排序").to_owned(),
    })
    .attached_menu()
    .width(124);
    let lines =
        settings_select(1u8..=10, Some(state.table.extra_lines + 1), |n| send(Action::RowLines(n)))
            .format_labels(move |n| format!("{} ×{n}", i18n.__("行高")))
            .attached_menu()
            .width(116);
    let pin = tool(
        Icon::PinAngleFill,
        i18n.__("固定首行"),
        Action::ToggleHeader,
        !state.table.scroll_header,
    );
    let footer = container(
        row![footer, pin, sort, lines, stats]
            .spacing(18)
            .align_y(Alignment::Center)
            .wrap()
            .vertical_spacing(4),
    )
    .padding([4, 12])
    .width(Length::Fill);
    let area =
        column![container(bar).center_y(SETTINGS_CONTROL_HEIGHT), rule::horizontal(1), grid_scroll]
            .width(Length::Fill)
            .height(Length::Fill);
    let shortcuts = Element::new(Shortcuts::Sheet {
        multiple,
        enabled: state.table.panel.is_none() && state.confirmation.is_none(),
    });
    // Clicking the formula bar explicitly restores normal text clipboard shortcuts.
    let grid_keys = column![Space::new().height(SETTINGS_CONTROL_HEIGHT + 1.0), shortcuts];
    column![stack![area, grid_keys], rule::horizontal(1), footer]
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}
