use super::*;
use std::collections::{BTreeMap, BTreeSet};
use std::ops::RangeInclusive;

pub(super) fn next_revision() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

pub(super) const FORMULA: &str = "memo-formula";

pub(super) use gateway_desktop_settings::memos::SheetFilter as Filter;

fn filter_matches(filter: &Filter, value: &str) -> bool {
    if !filter.values.is_empty() {
        return filter.values.contains(if value.trim().is_empty() { "" } else { value });
    }
    let lower = || value.to_lowercase();
    let query = || filter.query.trim().to_lowercase();
    match filter.condition {
        FilterCondition::Contains => lower().contains(&query()),
        FilterCondition::NotContains => !lower().contains(&query()),
        FilterCondition::Equals => lower() == query(),
        FilterCondition::NotEquals => lower() != query(),
        FilterCondition::Empty => value.trim().is_empty(),
        FilterCondition::NotEmpty => !value.trim().is_empty(),
    }
}

pub(super) struct FilterDraft {
    pub rules: Vec<FilterRule>,
    pub selected: usize,
    pub preset: Option<usize>,
    pub name: String,
}

impl FilterDraft {
    pub fn new(rules: &[FilterRule]) -> Self {
        Self {
            rules: if rules.is_empty() { vec![FilterRule::default()] } else { rules.to_vec() },
            selected: 0,
            preset: None,
            name: String::new(),
        }
    }

    pub fn can_save(&self, sheet: &Sheet) -> bool {
        let name = self.name.trim();
        !name.is_empty()
            && self.preset.is_none_or(|index| index < sheet.filter_presets.len())
            && sheet.filter_presets.iter().enumerate().all(|(index, preset)| {
                Some(index) == self.preset || preset.name != name
            })
    }
}

pub(super) enum Panel {
    Types(u16),
    Checkbox(u16, CheckboxLabels),
    Options {
        col: u16,
        multiple: bool,
        options: Vec<(String, [u8; 3])>,
    },
    MultiPicker(BTreeSet<String>),
    Picker(chrono::NaiveDateTime, chrono::NaiveDate),
    Filter(Option<u16>, Filter),
    FilterRules(FilterDraft),
    Color { hex: String, text: bool },
}

impl Panel {
    pub fn filter_mut(&mut self) -> Option<&mut Filter> {
        match self {
            Self::Filter(_, filter) => Some(filter),
            Self::FilterRules(draft) => draft.rules.get_mut(draft.selected).map(|rule| &mut rule.filter),
            _ => None,
        }
    }
}

#[derive(Default)]
pub(super) struct Table {
    pub locale: config_ui::DesktopLocale,
    pub context: Option<(iced::Point, CellMenu)>,
    pub sort: Option<(u16, bool)>,
    pub scroll_header: bool,
    pub extra_lines: u8,
    pub range_end: Option<u16>,
    pub hovered_column: Option<u16>,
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

pub(super) fn rgb(input: &str) -> Option<[u8; 3]> {
    let raw = input.trim().strip_prefix('#').unwrap_or(input.trim());
    if raw.len() != 6 || !raw.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let [_, r, g, b] = u32::from_str_radix(raw, 16).ok()?.to_be_bytes();
    Some([r, g, b])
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
    pub fn after_structure(&mut self, edit: SheetEdit, columns: RangeInclusive<u16>) {
        self.context = None;
        self.panel = None;
        self.range_end = None;
        self.editing_row = None;
        self.results.clear();
        let shifted = |col| edit.column_after(col, &columns);
        self.sort = self.sort.and_then(|(col, desc)| Some((shifted(col)?, desc)));
        self.filters = std::mem::take(&mut self.filters)
            .into_iter()
            .filter_map(|(col, filter)| {
                let key = match col {
                    Some(c) => Some(shifted(c)?),
                    None => None,
                };
                Some((key, filter))
            })
            .collect();
    }

    pub fn can_sort_column(&self, sheet: &Sheet, col: u16) -> bool {
        col < sheet.columns && !self.display(sheet, col).trim().is_empty()
    }

    pub fn active_sort(&self, sheet: &Sheet) -> Option<(u16, bool)> {
        self.sort.filter(|&(col, _)| self.can_sort_column(sheet, col))
    }

    pub fn rows(&self, sheet: &Sheet) -> Vec<u16> {
        let i18n = desktop_i18n::I18n::new(self.locale);
        let mut rows: Vec<_> = (0..sheet.rows).filter(|&r| self.visible(sheet, r)).collect();
        if let Some((col, descending)) = self.active_sort(sheet)
            && rows.len() > 1
        {
            rows[1..].sort_by(|&a, &b| {
                let value = |r| self.display_with(sheet, r * Sheet::MAX_COLUMNS + col, i18n);
                let (a, b) = (value(a), value(b));
                if a.is_empty() || b.is_empty() {
                    return a.is_empty().cmp(&b.is_empty());
                }
                let order = compare(sheet.cell_type(Sheet::MAX_COLUMNS + col), a, b, i18n);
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
            if !matches!(sheet.cell_type(key), ColumnType::Text)
                && !raw(sheet, key).starts_with('\'')
                && let Some(n) = number(value)
            {
                stats.sum += n;
                stats.numbers += 1;
            }
        }
        stats
    }

    pub fn display<'a>(&'a self, sheet: &'a Sheet, key: u16) -> &'a str {
        self.display_with(sheet, key, desktop_i18n::I18n::new(self.locale))
    }

    pub fn display_with<'a>(
        &'a self,
        sheet: &'a Sheet,
        key: u16,
        i18n: desktop_i18n::I18n,
    ) -> &'a str {
        let kind = sheet.cell_type(key);
        if matches!(kind, ColumnType::Text) {
            return raw(sheet, key);
        }
        let text = if let Some(result) = self.results.get(&key) {
            result.as_str()
        } else {
            let input = raw(sheet, key);
            if input.starts_with('=') {
                return if self.pending { "…" } else { "#ERROR!" };
            }
            input.strip_prefix('\'').unwrap_or(input)
        };
        if let ColumnType::Checkbox(labels) = kind
            && !text.is_empty()
            && let Some(state) = checked(labels, text, i18n)
        {
            let (yes, no) = checkbox_labels(labels, i18n);
            return if state { yes } else { no };
        }
        text
    }

    pub fn has_filters(&self, sheet: &Sheet) -> bool {
        !self.filters.is_empty() || !sheet.filter_rules.is_empty()
    }

    pub fn visible(&self, sheet: &Sheet, row: u16) -> bool {
        // The first row is the header. Filtering never changes cell addresses.
        let matches_rule = |column: Option<u16>, filter: &Filter| {
            let matches = |col| filter_matches(filter, self.display(sheet, row * Sheet::MAX_COLUMNS + col));
            match column {
                Some(col) => matches(col),
                None if matches!(
                    filter.condition,
                    FilterCondition::NotContains | FilterCondition::NotEquals | FilterCondition::Empty
                ) => (0..sheet.columns).all(matches),
                None => (0..sheet.columns).any(matches),
            }
        };
        row == 0
            || self.editing_row == Some(row)
            || (self.filters.iter().all(|(&column, filter)| matches_rule(column, filter))
                && sheet.filter_rules.iter().all(|rule| matches_rule(rule.column, &rule.filter)))
    }

    pub fn filter_columns<'a>(&'a self, sheet: &'a Sheet) -> impl Iterator<Item = u16> + 'a {
        (0..sheet.columns).filter(|&col| !self.display(sheet, col).trim().is_empty())
    }

    pub fn keys_to_fill(&self, sheet: &Sheet, selected: u16) -> Vec<u16> {
        if self.range_end.is_some() {
            let rows = self.rows(sheet);
            let columns = self.selection(selected).columns;
            return rows[self.selected_rows(&rows, selected)]
                .iter()
                .flat_map(|&r| columns.clone().map(move |c| r * Sheet::MAX_COLUMNS + c))
                .collect();
        }
        vec![selected]
    }

    pub fn recalculate(&mut self, sheet: &Sheet) -> Task<Message> {
        self.revision = next_revision();
        self.failed = false;
        self.pending = sheet.cells.iter().any(|(&key, c)| {
            !matches!(sheet.cell_type(key), ColumnType::Text) && c.value.starts_with('=')
        });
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
        let i18n = desktop_i18n::I18n::new(self.table.locale);
        let values = sheet
            .cells
            .iter()
            .filter(|(_, cell)| !cell.value.is_empty())
            .map(|(&key, cell)| {
                let value = match sheet.cell_type(key) {
                    ColumnType::Text => format!("'{}", cell.value),
                    ColumnType::Checkbox(labels) if !cell.value.starts_with(['=', '\'']) => {
                        match checked(labels, &cell.value, i18n) {
                            Some(true) => "TRUE".to_owned(),
                            Some(false) => "FALSE".to_owned(),
                            None => cell.value.clone(),
                        }
                    }
                    _ => cell.value.clone(),
                };
                (key, value)
            })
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
        self.finish_filter(sheet, column)
    }

    pub(super) fn finish_filter(&mut self, sheet: &Sheet, column: Option<u16>) -> Task<Message> {
        self.table.panel = None;
        self.table.range_end = None;
        self.table.editing_row = None;
        if !self.table.visible(sheet, self.cell / Sheet::MAX_COLUMNS) {
            self.cell = column.unwrap_or(self.cell % Sheet::MAX_COLUMNS);
        }
        operation::snap_to(self.id(GRID), scrollable::RelativeOffset { x: None, y: Some(0.0) })
    }
}

pub(super) fn temporal(kind: &ColumnType, value: &str) -> Option<chrono::NaiveDateTime> {
    use chrono::{NaiveDate, NaiveDateTime, NaiveTime};
    match kind {
        ColumnType::Date => {
            Some(NaiveDate::parse_from_str(value, "%Y-%m-%d").ok()?.and_time(NaiveTime::MIN))
        }
        ColumnType::Time => {
            Some(NaiveDate::default().and_time(NaiveTime::parse_from_str(value, "%H:%M").ok()?))
        }
        ColumnType::DateTime => NaiveDateTime::parse_from_str(value, "%Y-%m-%d %H:%M").ok(),
        _ => None,
    }
}

pub(super) fn checkbox_labels<'a>(
    labels: &'a CheckboxLabels,
    i18n: desktop_i18n::I18n,
) -> (&'a str, &'a str) {
    (labels.checked_or(i18n.__("已选")), labels.unchecked_or(i18n.__("未选")))
}

pub(super) fn checked(
    labels: &CheckboxLabels,
    value: &str,
    i18n: desktop_i18n::I18n,
) -> Option<bool> {
    let (yes, no) = checkbox_labels(labels, i18n);
    if value == yes {
        Some(true)
    } else if value.is_empty() || value == no {
        Some(false)
    } else if (labels.checked.is_empty() && value == CheckboxLabels::DEFAULT_CHECKED)
        || value == "1"
        || value.eq_ignore_ascii_case("true")
    {
        Some(true)
    } else if (labels.unchecked.is_empty() && value == CheckboxLabels::DEFAULT_UNCHECKED)
        || value == "0"
        || value.eq_ignore_ascii_case("false")
    {
        Some(false)
    } else {
        None
    }
}

pub(super) fn multi_choice_options<'a>(
    options: &'a [(String, [u8; 3])],
    value: &str,
) -> Option<Vec<&'a (String, [u8; 3])>> {
    if value.is_empty() {
        return Some(Vec::new());
    }
    let mut seen = vec![false; options.len()];
    let mut items = Vec::new();
    for raw_part in value.split([',', '，']) {
        let part = raw_part.trim();
        if part.is_empty() {
            return None;
        }
        let index = options.iter().position(|(label, _)| label == part)?;
        if std::mem::replace(&mut seen[index], true) {
            return None;
        }
        items.push(&options[index]);
    }
    Some(items)
}

pub(super) fn format_multi_choice(
    options: &[(String, [u8; 3])],
    selected: &BTreeSet<String>,
) -> String {
    options
        .iter()
        .filter(|(label, _)| selected.contains(label.as_str()))
        .map(|(label, _)| label.as_str())
        .collect::<Vec<_>>()
        .join(", ")
}

pub(super) fn normalize_multi_choice(
    options: &[(String, [u8; 3])],
    value: &str,
) -> Option<String> {
    let items = multi_choice_options(options, value)?;
    let selected: BTreeSet<String> = items.into_iter().map(|(label, _)| label.clone()).collect();
    Some(format_multi_choice(options, &selected))
}

pub(super) fn selected_multi_choice(
    options: &[(String, [u8; 3])],
    value: &str,
) -> BTreeSet<String> {
    value
        .split([',', '，'])
        .map(str::trim)
        .filter(|part| !part.is_empty() && options.iter().any(|(label, _)| label == *part))
        .map(str::to_owned)
        .collect()
}

pub(super) fn compatible_with(kind: &ColumnType, value: &str, i18n: desktop_i18n::I18n) -> bool {
    value.is_empty()
        || match kind {
            ColumnType::Auto | ColumnType::Text => true,
            ColumnType::Number => number(value).is_some(),
            ColumnType::Checkbox(labels) => checked(labels, value, i18n).is_some(),
            ColumnType::Choice(options) => options.iter().any(|(label, _)| label == value),
            ColumnType::MultiChoice(options) => multi_choice_options(options, value).is_some(),
            _ => temporal(kind, value).is_some(),
        }
}

#[cfg(test)]
pub(super) fn compatible(kind: &ColumnType, value: &str) -> bool {
    compatible_with(kind, value, desktop_i18n::I18n::new(config_ui::DesktopLocale::default()))
}

fn compare(kind: &ColumnType, a: &str, b: &str, i18n: desktop_i18n::I18n) -> std::cmp::Ordering {
    use ColumnType::*;
    match kind {
        Text | Choice(_) | MultiChoice(_) => a.cmp(b),
        Date | Time | DateTime => temporal(kind, a).cmp(&temporal(kind, b)).then_with(|| a.cmp(b)),
        Checkbox(labels) => checked(labels, a, i18n).cmp(&checked(labels, b, i18n)),
        Auto | Number => match (number(a), number(b)) {
            (Some(x), Some(y)) => x.total_cmp(&y),
            (Some(_), None) => std::cmp::Ordering::Less,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            _ => a.cmp(b),
        },
    }
}
