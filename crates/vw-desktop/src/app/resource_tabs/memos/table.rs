use super::*;
use std::collections::{BTreeMap, BTreeSet};
use std::ops::RangeInclusive;

pub(super) const FORMULA: &str = "memo-formula";

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum FilterCondition {
    #[default]
    Contains,
    NotContains,
    Equals,
    NotEquals,
    Empty,
    NotEmpty,
}

impl FilterCondition {
    pub fn needs_query(self) -> bool {
        !matches!(self, Self::Empty | Self::NotEmpty)
    }

    fn matches_all_columns(self) -> bool {
        matches!(self, Self::NotContains | Self::NotEquals | Self::Empty)
    }
}

#[derive(Clone, Default)]
pub(super) struct Filter {
    pub condition: FilterCondition,
    pub query: String,
    pub values: BTreeSet<String>,
}

impl Filter {
    pub fn empty(&self) -> bool {
        self.condition.needs_query() && self.query.trim().is_empty() && self.values.is_empty()
    }

    fn matches(&self, value: &str) -> bool {
        if !self.values.is_empty() {
            return self.values.contains(if value.trim().is_empty() { "" } else { value });
        }
        let lower = || value.to_lowercase();
        let query = || self.query.trim().to_lowercase();
        match self.condition {
            FilterCondition::Contains => lower().contains(&query()),
            FilterCondition::NotContains => !lower().contains(&query()),
            FilterCondition::Equals => lower() == query(),
            FilterCondition::NotEquals => lower() != query(),
            FilterCondition::Empty => value.trim().is_empty(),
            FilterCondition::NotEmpty => !value.trim().is_empty(),
        }
    }
}

pub(super) enum Panel {
    Filter(Option<u16>, Filter),
    Color { hex: String, same: bool, text: bool },
}

#[derive(Default)]
pub(super) struct Table {
    pub sort: Option<(u16, bool)>,
    pub scroll_header: bool,
    pub extra_lines: u8,
    pub range_end: Option<u16>,
    pub filters: BTreeMap<Option<u16>, Filter>,
    pub panel: Option<Panel>,
    pub results: CellValues,
    pub editing_row: Option<u16>,
    pub pending: bool,
    pub failed: bool,
    pub revision: u64,
}

pub(super) struct Selection {
    pub rows: RangeInclusive<u16>,
    pub columns: RangeInclusive<u16>,
}

impl Selection {
    pub fn keys(&self, rows: impl IntoIterator<Item = u16>) -> impl Iterator<Item = u16> {
        rows.into_iter()
            .filter(move |r| self.rows.contains(r))
            .flat_map(move |r| self.columns.clone().map(move |c| r * Sheet::MAX_COLUMNS + c))
    }
}

#[derive(Default)]
pub(super) struct Stats {
    pub count: usize,
    pub sum: f64,
    numbers: usize,
}

impl Stats {
    pub fn average(&self) -> Option<f64> {
        (self.numbers != 0).then(|| self.sum / self.numbers as f64)
    }
}

fn number(value: &str) -> Option<f64> {
    let value = value.trim();
    let (value, divisor) = value.strip_suffix('%').map_or((value, 1.0), |v| (v, 100.0));
    let value = value.strip_prefix(['$', '¥', '€', '£', '￥']).unwrap_or(value).trim();
    let parsed = if value.contains(',') {
        let (integer, fraction) = value.split_once('.').unwrap_or((value, ""));
        let mut groups = integer.trim_start_matches(['+', '-']).split(',');
        let first = groups.next()?;
        if !(1..=3).contains(&first.len())
            || !first.bytes().all(|b| b.is_ascii_digit())
            || !groups.all(|group| group.len() == 3 && group.bytes().all(|b| b.is_ascii_digit()))
            || fraction.contains(',')
        {
            return None;
        }
        value.replace(',', "").parse::<f64>().ok()?
    } else {
        value.parse::<f64>().ok()?
    };
    parsed.is_finite().then_some(parsed / divisor)
}

pub(super) fn raw(sheet: &Sheet, key: u16) -> &str {
    sheet.cells.get(&key).map_or("", |cell| cell.value.as_str())
}

impl Table {
    pub fn rows(&self, sheet: &Sheet) -> Vec<u16> {
        let mut rows: Vec<_> = (0..sheet.rows).filter(|&r| self.visible(sheet, r)).collect();
        if let Some((col, descending)) = self.sort
            && rows.len() > 1
        {
            rows[1..].sort_by(|&a, &b| {
                let value = |r| self.display(sheet, r * Sheet::MAX_COLUMNS + col);
                let (a, b) = (value(a), value(b));
                if a.is_empty() || b.is_empty() {
                    return a.is_empty().cmp(&b.is_empty());
                }
                let order = match (number(a), number(b)) {
                    (Some(x), Some(y)) => x.total_cmp(&y),
                    (Some(_), None) => std::cmp::Ordering::Less,
                    (None, Some(_)) => std::cmp::Ordering::Greater,
                    _ => a.cmp(b),
                };
                if descending { order.reverse() } else { order }
            });
        }
        rows
    }

    pub fn selected_rows(&self, rows: &[u16], anchor: u16) -> std::ops::Range<usize> {
        let pos = |key| rows.iter().position(|&r| r == key / Sheet::MAX_COLUMNS);
        match (pos(anchor), pos(self.range_end.unwrap_or(anchor))) {
            (Some(a), Some(b)) => a.min(b)..a.max(b) + 1,
            _ => 0..0,
        }
    }

    pub fn selection(&self, anchor: u16) -> Selection {
        let end = self.range_end.unwrap_or(anchor);
        let span = |a: u16, b: u16| a.min(b)..=a.max(b);
        Selection {
            rows: span(anchor / Sheet::MAX_COLUMNS, end / Sheet::MAX_COLUMNS),
            columns: span(anchor % Sheet::MAX_COLUMNS, end % Sheet::MAX_COLUMNS),
        }
    }

    pub fn stats(&self, sheet: &Sheet, keys: impl Iterator<Item = u16>) -> Stats {
        let mut stats = Stats::default();
        for key in keys {
            let value = self.display(sheet, key);
            if value.is_empty() {
                continue;
            }
            stats.count += 1;
            if !raw(sheet, key).starts_with('\'')
                && let Some(n) = number(value)
            {
                stats.sum += n;
                stats.numbers += 1;
            }
        }
        stats
    }

    pub fn display<'a>(&'a self, sheet: &'a Sheet, key: u16) -> &'a str {
        if let Some(result) = self.results.get(&key) {
            return result;
        }
        let input = raw(sheet, key);
        if input.starts_with('=') {
            if self.pending { "…" } else { "#ERROR!" }
        } else {
            input.strip_prefix('\'').unwrap_or(input)
        }
    }

    pub fn visible(&self, sheet: &Sheet, row: u16) -> bool {
        // The first row is the header. Filtering never changes cell addresses.
        row == 0
            || self.editing_row == Some(row)
            || self.filters.iter().all(|(column, filter)| {
                let matches =
                    |col| filter.matches(self.display(sheet, row * Sheet::MAX_COLUMNS + col));
                match column {
                    Some(col) => matches(*col),
                    None if filter.condition.matches_all_columns() => {
                        (0..sheet.columns).all(matches)
                    }
                    None => (0..sheet.columns).any(matches),
                }
            })
    }

    pub fn filter_columns<'a>(&'a self, sheet: &'a Sheet) -> impl Iterator<Item = u16> + 'a {
        (0..sheet.columns).filter(|&col| !self.display(sheet, col).trim().is_empty())
    }

    pub fn keys_to_fill(&self, sheet: &Sheet, selected: u16, same: bool) -> Vec<u16> {
        if self.range_end.is_some() {
            let rows = self.rows(sheet);
            let columns = self.selection(selected).columns;
            return rows[self.selected_rows(&rows, selected)]
                .iter()
                .flat_map(|&r| columns.clone().map(move |c| r * Sheet::MAX_COLUMNS + c))
                .collect();
        }
        let value = self.display(sheet, selected);
        if !same || self.pending || self.failed || value.is_empty() || selected < Sheet::MAX_COLUMNS
        {
            return vec![selected];
        }
        (1..sheet.rows)
            .map(|row| row * Sheet::MAX_COLUMNS + selected % Sheet::MAX_COLUMNS)
            .filter(|&key| self.display(sheet, key) == value)
            .collect()
    }

    pub fn recalculate(&mut self, sheet: &Sheet) -> Task<Message> {
        self.revision += 1;
        self.failed = false;
        self.pending = sheet.cells.values().any(|c| c.value.starts_with('='));
        if !self.pending {
            self.results.clear();
            return Task::none();
        }
        // Keep the last completed values for filtering while a new result is in flight.
        self.results.retain(|key, _| {
            let value = raw(sheet, *key);
            value.is_empty() || value.starts_with('=')
        });
        crate::app::message::after(
            Duration::from_millis(180),
            send(Action::Calculate(self.revision)),
        )
    }
}

impl Editor {
    pub(super) fn calculate(
        &self,
        revision: u64,
        book: &Notebook,
        scope: Option<&PreferencesScope>,
    ) -> Task<Message> {
        if self.table.revision != revision || !self.table.pending {
            return Task::none();
        }
        let Some(Note { body: Body::Sheet(sheet), .. }) = book.notes.get(self.selected) else {
            return Task::none();
        };
        let endpoint = gateway_client_endpoint();
        if scope != Some(&preferences_scope(&endpoint)) {
            return Task::none();
        }
        let values = sheet
            .cells
            .iter()
            .filter(|(_, cell)| !cell.value.is_empty())
            .map(|(&key, cell)| (key, cell.value.clone()))
            .collect();
        let target = self.window;
        Task::perform(
            async move {
                let client = GatewayClient::new(endpoint).ok()?;
                GatewayDesktopSettingsClient::new(client.transport().clone())
                    .evaluate_memo(&values)
                    .await
                    .ok()
            },
            move |values| windows::send_to(target, Action::Calculated(revision, values)),
        )
    }

    pub(super) fn filter(
        &mut self,
        sheet: &Sheet,
        column: Option<u16>,
        filter: Filter,
    ) -> Task<Message> {
        if filter.empty() {
            self.table.filters.remove(&column);
        } else {
            self.table.filters.insert(column, filter);
        }
        self.table.panel = None;
        self.table.range_end = None;
        self.table.editing_row = None;
        if !self.table.visible(sheet, self.cell / Sheet::MAX_COLUMNS) {
            self.cell = column.unwrap_or(self.cell % Sheet::MAX_COLUMNS);
        }
        operation::snap_to(self.id(GRID), scrollable::RelativeOffset { x: None, y: Some(0.0) })
    }
}
