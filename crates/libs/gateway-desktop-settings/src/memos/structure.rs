use super::Sheet;
use std::collections::BTreeMap;
use std::ops::RangeInclusive;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SheetEdit {
    ShiftRight,
    ShiftDown,
    ShiftLeft,
    ShiftUp,
    RowsAbove(u16),
    RowsBelow(u16),
    ColumnsLeft(u16),
    ColumnsRight(u16),
    DeleteRows,
    DeleteEmptyRows,
    DeleteColumns,
    MoveColumn { from: u16, to: u16 },
}

impl SheetEdit {
    pub fn column_after(self, col: u16, columns: &RangeInclusive<u16>) -> Option<u16> {
        match self {
            Self::ColumnsLeft(n) if col >= *columns.start() => Some(col + n),
            Self::ColumnsRight(n) if col > *columns.end() => Some(col + n),
            Self::DeleteColumns if columns.contains(&col) => None,
            Self::DeleteColumns if col > *columns.end() => {
                Some(col - columns.clone().count() as u16)
            }
            Self::MoveColumn { from, to } if col == from => Some(to),
            Self::MoveColumn { from, to } if from < col && col <= to => Some(col - 1),
            Self::MoveColumn { from, to } if to <= col && col < from => Some(col + 1),
            _ => Some(col),
        }
    }
}

fn remap<T>(map: &mut BTreeMap<u16, T>, index: impl Fn(u16) -> Option<u16>) {
    *map = std::mem::take(map).into_iter().filter_map(|(i, x)| Some((index(i)?, x))).collect();
}

impl Sheet {
    fn remap_columns(&mut self, edit: SheetEdit, columns: &RangeInclusive<u16>) {
        let col = |c| edit.column_after(c, columns);
        remap(&mut self.column_widths, col);
        remap(&mut self.column_types, col);
        for rules in std::iter::once(&mut self.filter_rules)
            .chain(self.filter_presets.iter_mut().map(|preset| &mut preset.rules))
        {
            rules.retain_mut(|rule| {
                if let Some(old) = rule.column {
                    let Some(new) = col(old) else { return false };
                    rule.column = Some(new);
                }
                true
            });
        }
        let stride = Self::MAX_COLUMNS;
        remap(&mut self.cells, |k| Some(k / stride * stride + col(k % stride)?));
    }

    pub fn row_is_empty(&self, row: u16) -> bool {
        (0..self.columns).all(|c| {
            self.cells.get(&(row * Self::MAX_COLUMNS + c)).is_none_or(|cell| cell.value.is_empty())
        })
    }

    // Rows are in display order. Only visible rows participate in partial shifts.
    pub fn edit_range(
        &mut self,
        edit: SheetEdit,
        visible: &[u16],
        selected: std::ops::Range<usize>,
        columns: RangeInclusive<u16>,
    ) -> Option<u16> {
        use SheetEdit::*;
        // Column moves include rows hidden by filters and do not depend on the selection.
        if let MoveColumn { from, to } = edit {
            if from == to || from >= self.columns || to >= self.columns {
                return None;
            }
            self.remap_columns(edit, &columns);
            return Some(to);
        }
        let mut seen = [false; Self::MAX_ROWS as usize];
        if visible.iter().any(|&r| r >= self.rows || std::mem::replace(&mut seen[r as usize], true))
        {
            return None;
        }
        let rows = visible.get(selected.clone())?;
        let top = *rows.first()?;
        let left = *columns.start();
        if columns.is_empty() || *columns.end() >= self.columns {
            return None;
        }
        let stride = Self::MAX_COLUMNS;
        let mut target = (top, left);
        match edit {
            MoveColumn { .. } => unreachable!(),
            DeleteEmptyRows => {
                let empty: Vec<_> =
                    rows.iter().copied().filter(|&r| self.row_is_empty(r)).collect();
                return self.edit_range(DeleteRows, &empty, 0..empty.len(), columns);
            }
            RowsAbove(_) | RowsBelow(_) | DeleteRows => {
                let at = if matches!(edit, RowsBelow(_)) { rows.last()? + 1 } else { top };
                let count = match edit {
                    DeleteRows => 0,
                    RowsAbove(n) | RowsBelow(n) if n > 0 && n <= Self::MAX_ROWS - self.rows => n,
                    _ => return None,
                };
                let row = |r| {
                    if edit == DeleteRows {
                        (!rows.contains(&r))
                            .then(|| r - rows.iter().filter(|&&i| i < r).count() as u16)
                    } else {
                        Some(if r >= at { r + count } else { r })
                    }
                };
                remap(&mut self.row_heights, row);
                remap(&mut self.cells, |k| Some(row(k / stride)? * stride + k % stride));
                if edit == DeleteRows {
                    self.rows = self.rows.saturating_sub(rows.len() as u16).max(1);
                    target.0 =
                        (top - rows.iter().filter(|&&r| r < top).count() as u16).min(self.rows - 1);
                } else {
                    self.rows += count;
                    target.0 = at;
                }
            }
            ColumnsLeft(_) | ColumnsRight(_) | DeleteColumns => {
                let at = if matches!(edit, ColumnsRight(_)) { columns.end() + 1 } else { left };
                let count = match edit {
                    DeleteColumns => columns.clone().count() as u16,
                    ColumnsLeft(n) | ColumnsRight(n) if n > 0 && n <= stride - self.columns => n,
                    _ => return None,
                };
                self.remap_columns(edit, &columns);
                self.columns = if edit == DeleteColumns {
                    (self.columns - count).max(1)
                } else {
                    self.columns + count
                };
                target.1 = at.min(self.columns - 1);
            }
            ShiftLeft | ShiftRight => {
                let width = columns.clone().count() as u16;
                let affected = |k| rows.contains(&(k / stride)) && k % stride >= left;
                if edit == ShiftRight {
                    let end = self
                        .cells
                        .keys()
                        .copied()
                        .filter(|&k| affected(k))
                        .map(|k| k % stride + 1)
                        .max()
                        .unwrap_or(left);
                    if end + width > stride {
                        return None;
                    }
                    self.columns = self.columns.max(end + width);
                }
                remap(&mut self.cells, |k| {
                    if !affected(k) {
                        Some(k)
                    } else if edit == ShiftRight {
                        Some(k + width)
                    } else {
                        (!columns.contains(&(k % stride))).then(|| k - width)
                    }
                });
            }
            ShiftUp | ShiftDown => {
                let tail = &visible[selected.start..];
                let mut dest: Vec<_> = (0..self.rows).map(Some).collect();
                for (i, &r) in tail.iter().enumerate() {
                    dest[r as usize] = if edit == ShiftUp {
                        i.checked_sub(rows.len()).map(|j| tail[j])
                    } else {
                        let j = i + rows.len();
                        Some(
                            tail.get(j)
                                .copied()
                                .unwrap_or_else(|| self.rows + (j - tail.len()) as u16),
                        )
                    };
                }
                let row = |k| {
                    if columns.contains(&(k % stride)) {
                        dest[(k / stride) as usize]
                    } else {
                        Some(k / stride)
                    }
                };
                let end = self.cells.keys().filter_map(|&k| row(k)).max().unwrap_or(0) + 1;
                if end > Self::MAX_ROWS {
                    return None;
                }
                self.rows = self.rows.max(end);
                remap(&mut self.cells, |k| Some(row(k)? * stride + k % stride));
            }
        }
        Some(target.0 * stride + target.1)
    }
}
