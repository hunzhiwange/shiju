use super::shortcuts::Shortcuts;
use super::*;
use crate::app::components::system_settings_common::SETTINGS_CONTROL_HEIGHT;
use iced::alignment::Horizontal;
use iced::theme::palette::mix;
use iced::widget::{canvas, column};

mod context;
mod selection;

const INDEX: f32 = 44.0;
const HEIGHT: f32 = 30.0;
const HEADER_TOOL_WIDTH: f32 = 24.0;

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
    i18n: I18n,
) -> View<'static> {
    let table = &state.table;
    let height = row_height(sheet, table, key / Sheet::MAX_COLUMNS);
    let active = state.cell == key;
    let highlight_pointer = !context::is_open(state);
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
    let kind = sheet.cell_type(key);
    let calculated = !matches!(kind, ColumnType::Text)
        && (cell.value.starts_with('=') || table.results.contains_key(&key));
    let picker = !readonly && !calculated && kind.uses_picker();
    let display = table.display_with(sheet, key, i18n);
    let invalid = !calculated && !table::compatible_with(kind, display, i18n);
    let selected = active && table.range_end.is_none();
    let with_picker = |content: View<'static>| -> View<'static> {
        if !picker {
            return content;
        }
        let (symbol, marked) = match kind {
            ColumnType::Choice(_) | ColumnType::MultiChoice(_) => (Icon::ChevronDown, false),
            ColumnType::Checkbox(labels) if table::checked(labels, display, i18n) == Some(true) => {
                (Icon::CheckSquare, true)
            }
            ColumnType::Checkbox(_) => (Icon::Square, false),
            _ => (panels::types::symbol(kind), false),
        };
        let trigger = button(icon(symbol, marked))
            .padding(4)
            .style(|theme, status| quiet(theme, status, false))
            .on_press(send(Action::PickCell(key)));
        row![container(content).width(Length::Fill), trigger]
            .align_y(Alignment::Center)
            .padding(iced::Padding::default().right(4))
            .into()
    };
    if !readonly
        && selected
        && !calculated
        && !matches!(kind, ColumnType::Choice(_) | ColumnType::MultiChoice(_))
    {
        let value = match kind {
            ColumnType::Checkbox(_) if !cell.value.starts_with('\'') => display,
            _ => &cell.value,
        };
        let input = settings_text_input("", value)
            .id(state.id(CELL_INPUT))
            .font(font)
            .align_x(align)
            .padding([4, 8])
            .on_input(|value| send(Action::CellValue(value)))
            .on_submit_maybe(next.map(|key| send(Action::SelectCell(key))))
            .style(move |theme, status| {
                let mut style = settings_text_input_style(theme, status);
                style.value = if invalid {
                    theme.palette().danger
                } else {
                    ink(theme, fill_color(theme, fill), text_color)
                };
                style.background = Color::TRANSPARENT.into();
                style.border = Border::default();
                style
            });
        return container(with_picker(input.into()))
            .width(width)
            .center_y(height)
            .style(move |theme: &Theme| container::Style {
                background: Some(fill_color(theme, fill).into()),
                border: Border { width: 2.0, color: accent(theme), radius: 2.0.into() },
                ..Default::default()
            })
            .into();
    }
    let label =
        text(display.chars().take(128 * (height / 20.0).ceil() as usize).collect::<String>())
            .size(SETTINGS_CONTROL_TEXT_SIZE)
            .font(font)
            .width(Length::Fill)
            .align_x(align)
            .wrapping(if height > HEIGHT {
                text::Wrapping::WordOrGlyph
            } else {
                text::Wrapping::None
            });
    let readonly_checkbox = !picker
        && matches!(
            kind,
            ColumnType::Checkbox(labels) if table::checked(labels, display, i18n).is_some()
        );
    let content: View<'static> = match kind {
        ColumnType::Checkbox(labels) if readonly_checkbox => {
            let checked = table::checked(labels, display, i18n) == Some(true);
            let glyph = icon(if checked { Icon::CheckSquare } else { Icon::Square }, checked);
            row![container(label).width(Length::Fill), container(glyph).padding(4)]
                .align_y(Alignment::Center)
                .padding(iced::Padding::default().right(4))
                .into()
        }
        ColumnType::Choice(options) => {
            let color = options
                .iter()
                .find(|(name, _)| name == display)
                .map(|(_, color)| panels::types::dot(*color));
            row![color, label].align_y(Alignment::Center).spacing(5).into()
        }
        ColumnType::MultiChoice(options) => {
            if let Some(items) =
                table::multi_choice_options(options, display).filter(|items| !items.is_empty())
            {
                let chips = items.into_iter().map(|(name, color)| {
                    row![
                        panels::types::dot(*color),
                        text(name.chars().take(128).collect::<String>())
                            .size(SETTINGS_CONTROL_TEXT_SIZE)
                            .font(font)
                            .wrapping(text::Wrapping::None),
                    ]
                    .align_y(Alignment::Center)
                    .spacing(5)
                    .into()
                });
                let list: View<'static> = if height > HEIGHT {
                    row(chips).spacing(10).wrap().vertical_spacing(4).into()
                } else {
                    row(chips).spacing(10).align_y(Alignment::Center).into()
                };
                container(list).width(Length::Fill).align_x(align).into()
            } else {
                label.into()
            }
        }
        _ => label.into(),
    };
    let on_press =
        if selected && picker && matches!(kind, ColumnType::Choice(_) | ColumnType::MultiChoice(_))
        {
            Action::PickCell(key)
        } else {
            Action::SelectCell(key)
        };
    button(container(with_picker(content)).center_y(Length::Fill))
        .padding(iced::Padding::default().left(8).right(if picker || readonly_checkbox {
            0
        } else {
            8
        }))
        .clip(true)
        .width(width)
        .height(height)
        .on_press(send(on_press))
        .style(move |theme: &Theme, status| {
            let mut style = quiet(theme, status, false);
            let base = fill_color(theme, fill);
            let bg = match status {
                _ if active => base,
                _ if in_selection => mix(base, accent(theme), 0.14),
                button::Status::Hovered if highlight_pointer => mix(base, accent(theme), 0.08),
                button::Status::Pressed if highlight_pointer => mix(base, accent(theme), 0.14),
                _ => base,
            };
            style.background = Some(bg.into());
            style.text_color =
                if invalid { theme.palette().danger } else { ink(theme, bg, text_color) };
            style.border = if selected {
                Border { width: 2.0, color: accent(theme), radius: 2.0.into() }
            } else {
                Border::default()
            };
            style
        })
        .into()
}

fn row_height(sheet: &Sheet, table: &Table, row: u16) -> f32 {
    if let Some(&height) = sheet.row_heights.get(&row) {
        return height.into();
    }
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
    insert_count: u16,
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
    let kind = sheet.cell_type(key);
    let editable = !readonly && !matches!(kind, ColumnType::Choice(_) | ColumnType::MultiChoice(_));
    let calculated = !matches!(kind, ColumnType::Text)
        && (value.starts_with('=') || table.results.contains_key(&key));
    let display = table.display_with(sheet, key, i18n);
    let bar_value = match kind {
        ColumnType::Checkbox(_) if !value.starts_with(['=', '\'']) => display,
        _ => value,
    };
    let placeholder = match kind {
        ColumnType::Date => "YYYY-MM-DD",
        ColumnType::Time => "HH:MM",
        ColumnType::DateTime => "YYYY-MM-DD HH:MM",
        ColumnType::Number => i18n.__("数字"),
        ColumnType::Text => i18n.__("文本"),
        ColumnType::Choice(_) | ColumnType::MultiChoice(_) => i18n.__("请选择"),
        _ => i18n.__("输入内容或以 = 开始的公式"),
    };
    let warning =
        (!value.starts_with('=') && !table::compatible_with(kind, display, i18n)).then(|| {
            text(i18n.__("格式不匹配"))
                .size(12)
                .style(|t: &Theme| text::Style { color: Some(t.palette().danger) })
        });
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
            settings_text_input(placeholder, bar_value)
                .id(state.id(FORMULA))
                .on_input_maybe(editable.then_some(|value| send(Action::FormulaValue(value))))
                .on_submit_maybe(
                    editable.then_some(next).flatten().map(|key| send(Action::SelectCell(key)))
                )
                .style(|theme, status| {
                    let mut style = settings_text_input_style(theme, status);
                    style.value = theme.palette().text;
                    style.background = Color::TRANSPARENT.into();
                    style.border = Border::default();
                    style
                }),
            warning,
            calculate,
        ]
        .align_y(Alignment::Center);
    let col_width = ((width - INDEX - 14.0) / 7.0 - 1.0).clamp(120.0, 240.0);
    let widths: Vec<_> = (0..sheet.columns)
        .map(|c| sheet.column_widths.get(&c).copied().map(f32::from).unwrap_or(col_width))
        .collect();
    let xs = selection::edges(INDEX + 1.0, widths.iter().copied());
    let filtered = table.has_filters(sheet);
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
        let col_width = widths[col as usize];
        let filtered = table.filters.contains_key(&Some(col));
        let filter = tool_with_width(
            Icon::Funnel,
            i18n.__("筛选此列"),
            Action::ShowFilter(Some(col)),
            filtered,
            HEADER_TOOL_WIDTH,
        );
        let kind = sheet.column_types.get(&col).unwrap_or(&ColumnType::Auto);
        let type_button = (!readonly && table.hovered_column == Some(col)).then(|| {
            let marked = !matches!(kind, ColumnType::Auto);
            // The text glyph occupies less of its SVG view box than the funnel.
            let size = if matches!(kind, ColumnType::Text) { 22 } else { 16 };
            let glyph = icon(panels::types::symbol(kind), marked).width(size).height(size);
            let control = button(container(glyph).center(Length::Fill))
                .padding(0)
                .width(HEADER_TOOL_WIDTH)
                .height(HEADER_TOOL_WIDTH)
                .on_press(send(Action::ShowTypes(col)))
                .style(move |theme, status| {
                    let mut style = quiet(theme, status, marked);
                    style.background = None;
                    style
                });
            container(resource_tooltip(control, i18n.__("设置列类型"), None)).center_y(HEIGHT)
        });
        let label = heading(
            letter(col).to_string(),
            col_width,
            HEIGHT,
            selection.columns.contains(&col) || filtered,
        );
        let label = if readonly {
            button(label)
                .padding(0)
                .style(button::text)
                .on_press(send(Action::SelectRange(
                    col,
                    rows.last().copied().unwrap_or(0) * Sheet::MAX_COLUMNS + col,
                )))
                .into()
        } else {
            label
        };
        header = header.push(
            stack![
                label,
                type_button,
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
            row![heading((r + 1).to_string(), INDEX, row_height(sheet, table, r), marked)]
                .spacing(1);
        for col in 0..sheet.columns {
            let index = r * Sheet::MAX_COLUMNS + col;
            line = line.push(cell_view(
                state,
                sheet,
                index,
                sheet.cells.get(&index).unwrap_or(&empty),
                widths[col as usize],
                marked && selection.columns.contains(&col),
                next,
                readonly,
                i18n,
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
    let layer = |items: &[u16], offset: usize, top: f32, header_end| {
        canvas(selection::Layer {
            rows: items.to_vec(),
            selected: chosen.start.saturating_sub(offset).min(items.len())
                ..chosen.end.saturating_sub(offset).min(items.len()),
            columns: multiple.then(|| selection.columns.clone()),
            xs: xs.clone(),
            ys: selection::edges(top, items.iter().map(|&r| row_height(sheet, table, r))),
            readonly,
            anchor: key,
            header_end,
            hovered_column: table.hovered_column,
        })
        .width(Length::Fill)
        .height(Length::Fill)
    };
    let pinned = usize::from(!table.scroll_header);
    let body = scrollable(stack![grid, layer(&rows[pinned..], pinned, 0.0, None)])
        .direction(scrollable::Direction::Vertical(scrollbar()))
        .height(Length::Fill)
        .id(state.id(GRID));
    let header_end = (!readonly).then(|| rows.last().copied().unwrap_or(0) * Sheet::MAX_COLUMNS);
    let fixed = stack![fixed, layer(&rows[..pinned], 0, HEIGHT + 1.0, header_end)]
        .height(HEIGHT + pinned as f32 * (row_height(sheet, table, 0) + 1.0));
    let content = container(column![fixed, body].spacing(1))
        .width(6.0 + xs.last().copied().unwrap())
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
    let active_sort = table.active_sort(sheet);
    let selected_sort = active_sort.map_or(0, |(col, desc)| 1 + 2 * col + u16::from(desc));
    let sort_options = std::iter::once(0).chain(
        (0..sheet.columns)
            .filter(|&col| table.can_sort_column(sheet, col))
            .flat_map(|col| [1 + 2 * col, 2 + 2 * col]),
    );
    let sort_label = |index: u16, title_limit: usize| {
        let Some(order) = index.checked_sub(1) else { return i18n.__("排序").to_owned() };
        let col = order / 2;
        let letter = letter(col);
        let direction = i18n.__(if order % 2 == 0 { "升序" } else { "降序" });
        let title = table.display_with(sheet, col, i18n).trim();
        let mut chars = title.chars();
        let mut title: String = chars.by_ref().take(title_limit).collect();
        if chars.next().is_some() {
            title.push('…');
        }
        format!("{letter} · {title} · {direction}")
    };
    let sort = settings_select(sort_options, Some(selected_sort), |index| {
        send(Action::Sort(index.checked_sub(1).map(|v| (v / 2, v % 2 == 1))))
    })
    .format_labels(|&index| sort_label(index, 20))
    .format_option_tooltips(|&index| sort_label(index, usize::MAX))
    .trigger_label(match active_sort {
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
        cell_editable: editable && !calculated,
        enabled: state.table.panel.is_none() && state.confirmation.is_none(),
    });
    // Clicking the formula bar explicitly restores normal text clipboard shortcuts.
    let grid_keys = column![Space::new().height(SETTINGS_CONTROL_HEIGHT + 1.0), shortcuts];
    let grid = column![stack![area, grid_keys], rule::horizontal(1), footer]
        .width(Length::Fill)
        .height(Length::Fill)
        .into();
    context::wrap(grid, sheet, state, insert_count, i18n, width)
}
