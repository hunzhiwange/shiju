use super::*;

const TOO_LARGE: &str = "粘贴范围超过表格上限（200 行、26 列）";
const FILTERED: &str = "可见行不足，请先清除筛选再粘贴";
const INVALID_CHOICE: &str = "单选列仅允许粘贴已有选项";
const INVALID_MULTI_CHOICE: &str = "多选列仅允许粘贴已有选项";
// Memo JSON uses Axum's default body limit. In particular, don't multiply
// a large clipboard string by every selected cell before checking its size.
const MAX_PASTE_BYTES: usize = 2 * 1024 * 1024;
const TOO_MUCH_TEXT: &str = "粘贴内容过大，请分批粘贴";

// Excel's plain-text clipboard format is TSV with doubled quotes inside
// quoted fields. Empty rows are significant, including a final empty cell.
fn parse(text: &str, transpose: bool) -> Result<Vec<Vec<String>>, &'static str> {
    let (max_rows, max_columns) = if transpose {
        (Sheet::MAX_COLUMNS, Sheet::MAX_ROWS)
    } else {
        (Sheet::MAX_ROWS, Sheet::MAX_COLUMNS)
    };
    let mut chars = text.chars().peekable();
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let tabular = text.contains(['\t', '\r', '\n']);
    while let Some(ch) = chars.next() {
        if quoted {
            if ch != '"' {
                field.push(ch);
            } else if chars.next_if_eq(&'"').is_some() {
                field.push('"');
            } else {
                quoted = false;
            }
            continue;
        }
        match ch {
            '"' if tabular && field.is_empty() => quoted = true,
            '\t' | '\r' | '\n' => {
                row.push(std::mem::take(&mut field));
                if ch == '\t' {
                    if row.len() >= usize::from(max_columns) {
                        return Err(TOO_LARGE);
                    }
                    continue;
                }
                if ch == '\r' {
                    chars.next_if_eq(&'\n');
                }
                rows.push(std::mem::take(&mut row));
                if rows.len() > usize::from(max_rows) {
                    return Err(TOO_LARGE);
                }
            }
            _ => field.push(ch),
        }
    }
    if quoted {
        return Err("无法识别粘贴内容，请检查单元格引号");
    }
    if !field.is_empty() || !row.is_empty() || !text.ends_with(['\r', '\n']) {
        row.push(field);
        rows.push(row);
    }
    if rows.len() > usize::from(max_rows) {
        return Err(TOO_LARGE);
    }
    Ok(rows)
}

impl Table {
    pub(super) fn copy_cells(&self, sheet: &Sheet, anchor: u16) -> String {
        self.copy_range(sheet, anchor, false)
    }

    pub(super) fn copy_source(&self, sheet: &Sheet, anchor: u16) -> String {
        self.copy_range(sheet, anchor, true)
    }

    fn copy_range(&self, sheet: &Sheet, anchor: u16, source: bool) -> String {
        let range = self.selection(anchor);
        let mut output = String::new();
        let rows = self.rows(sheet);
        for &row in &rows[self.selected_rows(&rows, anchor)] {
            for col in range.columns.clone() {
                if col != *range.columns.start() {
                    output.push('\t');
                }
                let key = row * Sheet::MAX_COLUMNS + col;
                let value = if source { raw(sheet, key) } else { self.display(sheet, key) };
                if value.contains(['\t', '\r', '\n', '"']) {
                    output.push('"');
                    output.push_str(&value.replace('"', "\"\""));
                    output.push('"');
                } else {
                    output.push_str(value);
                }
            }
            output.push_str("\r\n");
        }
        output
    }

    pub(super) fn paste_cells(
        &mut self,
        sheet: &mut Sheet,
        anchor: &mut u16,
        text: &str,
    ) -> Result<(), &'static str> {
        if text.len() > MAX_PASTE_BYTES {
            return Err(TOO_MUCH_TEXT);
        }
        let data = parse(text, false)?;
        self.paste_data(sheet, anchor, data)
    }

    pub(super) fn paste_transposed(
        &mut self,
        sheet: &mut Sheet,
        anchor: &mut u16,
        text: &str,
    ) -> Result<(), &'static str> {
        if text.len() > MAX_PASTE_BYTES {
            return Err(TOO_MUCH_TEXT);
        }
        let data = parse(text, true)?;
        let mut rotated =
            vec![vec![String::new(); data.len()]; data.iter().map(Vec::len).max().unwrap_or(0)];
        for (r, row) in data.into_iter().enumerate() {
            for (c, value) in row.into_iter().enumerate() {
                rotated[c][r] = value;
            }
        }
        self.paste_data(sheet, anchor, rotated)
    }

    fn paste_data(
        &mut self,
        sheet: &mut Sheet,
        anchor: &mut u16,
        data: Vec<Vec<String>>,
    ) -> Result<(), &'static str> {
        let range = self.selection(*anchor);
        let left = *range.columns.start();
        let ordered = self.rows(sheet);
        let selection = self.selected_rows(&ordered, *anchor);
        let width = data.iter().map(Vec::len).max().unwrap_or(1);
        let fill = data.len() == 1 && width == 1 && self.range_end.is_some();
        let columns = if fill { range.columns.count() } else { width } as u16;
        if left + columns > Sheet::MAX_COLUMNS {
            return Err(TOO_LARGE);
        }
        // Resolve the entire destination before touching values. A pasted value
        // can itself change which rows match the current filter.
        let limit = if !self.has_filters(sheet) { Sheet::MAX_ROWS } else { sheet.rows };
        if selection.is_empty() {
            return Err(FILTERED);
        }
        let dest = if fill { &ordered[selection] } else { &ordered[selection.start..] };
        let rows: Vec<_> = dest
            .iter()
            .copied()
            .chain(sheet.rows..limit)
            .take(if fill { dest.len() } else { data.len() })
            .collect();
        if rows.len() < data.len() {
            return Err(if !self.has_filters(sheet) { TOO_LARGE } else { FILTERED });
        }
        let bottom = *rows.last().ok_or(FILTERED)?;
        if fill
            && data[0][0].len().saturating_mul(rows.len() * usize::from(columns)) > MAX_PASTE_BYTES
        {
            return Err(TOO_MUCH_TEXT);
        }
        for (index, &row) in rows.iter().enumerate() {
            for col in 0..columns {
                let key = row * Sheet::MAX_COLUMNS + left + col;
                let value = if fill {
                    data[0][0].as_str()
                } else {
                    data[index].get(usize::from(col)).map_or("", String::as_str)
                };
                match sheet.cell_type(key) {
                    ColumnType::Choice(options)
                        if !value.is_empty()
                            && !options.iter().any(|(label, _)| label == value) =>
                    {
                        return Err(INVALID_CHOICE);
                    }
                    ColumnType::MultiChoice(options)
                        if table::normalize_multi_choice(options, value).is_none() =>
                    {
                        return Err(INVALID_MULTI_CHOICE);
                    }
                    _ => {}
                }
            }
        }
        for (index, &row) in rows.iter().enumerate() {
            for col in 0..columns {
                let key = row * Sheet::MAX_COLUMNS + left + col;
                let value = if fill {
                    data[0][0].as_str()
                } else {
                    data[index].get(usize::from(col)).map_or("", String::as_str)
                };
                let stored = match sheet.cell_type(key) {
                    ColumnType::MultiChoice(options) => {
                        table::normalize_multi_choice(options, value).unwrap_or_default()
                    }
                    _ => value.to_owned(),
                };
                let cell = sheet.cells.entry(key).or_default();
                cell.value = stored;
                if *cell == Cell::default() {
                    sheet.cells.remove(&key);
                }
                self.results.remove(&key);
            }
        }
        sheet.rows = sheet.rows.max(rows.iter().max().copied().unwrap_or(bottom) + 1);
        sheet.columns = sheet.columns.max(left + columns);
        *anchor = rows[0] * Sheet::MAX_COLUMNS + left;
        let end = bottom * Sheet::MAX_COLUMNS + left + columns - 1;
        self.range_end = (end != *anchor).then_some(end);
        self.editing_row = None;
        Ok(())
    }
}
