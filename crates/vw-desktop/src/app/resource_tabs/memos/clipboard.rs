use super::*;

const TOO_LARGE: &str = "粘贴范围超过表格上限（200 行、26 列）";
const FILTERED: &str = "可见行不足，请先清除筛选再粘贴";
// Memo JSON uses Axum's default body limit. In particular, don't multiply
// a large clipboard string by every selected cell before checking its size.
const MAX_PASTE_BYTES: usize = 2 * 1024 * 1024;
const TOO_MUCH_TEXT: &str = "粘贴内容过大，请分批粘贴";

// Excel's plain-text clipboard format is TSV with doubled quotes inside
// quoted fields. Empty rows are significant, including a final empty cell.
fn parse(text: &str) -> Result<Vec<Vec<String>>, &'static str> {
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
                    if row.len() >= usize::from(Sheet::MAX_COLUMNS) {
                        return Err(TOO_LARGE);
                    }
                    continue;
                }
                if ch == '\r' {
                    chars.next_if_eq(&'\n');
                }
                rows.push(std::mem::take(&mut row));
                if rows.len() > usize::from(Sheet::MAX_ROWS) {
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
    if rows.len() > usize::from(Sheet::MAX_ROWS) {
        return Err(TOO_LARGE);
    }
    Ok(rows)
}

impl Table {
    pub(super) fn copy_cells(&self, sheet: &Sheet, anchor: u16) -> String {
        let range = self.selection(anchor);
        let mut output = String::new();
        let rows = self.rows(sheet);
        for &row in &rows[self.selected_rows(&rows, anchor)] {
            for col in range.columns.clone() {
                if col != *range.columns.start() {
                    output.push('\t');
                }
                let value = self.display(sheet, row * Sheet::MAX_COLUMNS + col);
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
        let data = parse(text)?;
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
        let limit = if self.filters.is_empty() { Sheet::MAX_ROWS } else { sheet.rows };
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
            return Err(if self.filters.is_empty() { TOO_LARGE } else { FILTERED });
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
                let cell = sheet.cells.entry(key).or_default();
                cell.value = value.to_owned();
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
