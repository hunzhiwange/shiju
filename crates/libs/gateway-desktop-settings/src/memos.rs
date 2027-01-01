use crate::{GatewayDesktopSettingsClient, NoteChanges};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Notebook {
    pub revision: u64,
    pub notes: Vec<Note>,
}

impl Notebook {
    pub fn valid(&self) -> bool {
        self.notes.iter().all(Note::valid)
    }
}

impl Note {
    pub fn valid(&self) -> bool {
        self.modified != 0 && !matches!(&self.body, Body::Sheet(sheet) if !sheet.valid())
    }
}

#[derive(Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct ListPlacement {
    pub pinned: bool,
    pub archived: bool,
    pub trashed: bool,
    pub rank: usize,
}

impl ListPlacement {
    fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Note {
    #[serde(default, skip_serializing_if = "ListPlacement::is_default")]
    pub placement: ListPlacement,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attachments: Vec<crate::note_files::Attachment>,
    pub title: String,
    pub modified: i64,
    pub body: Body,
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Body {
    Text(String),
    Sheet(Sheet),
}

#[derive(Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct CheckboxLabels {
    #[serde(skip_serializing_if = "String::is_empty")]
    pub checked: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub unchecked: String,
}

impl CheckboxLabels {
    pub const DEFAULT_CHECKED: &'static str = "已选";
    pub const DEFAULT_UNCHECKED: &'static str = "未选";

    pub fn is_default(&self) -> bool {
        self.checked.is_empty() && self.unchecked.is_empty()
    }

    pub fn checked_or<'a>(&'a self, default: &'a str) -> &'a str {
        if self.checked.is_empty() { default } else { &self.checked }
    }

    pub fn unchecked_or<'a>(&'a self, default: &'a str) -> &'a str {
        if self.unchecked.is_empty() { default } else { &self.unchecked }
    }

    pub fn checked_text(&self) -> &str {
        self.checked_or(Self::DEFAULT_CHECKED)
    }

    pub fn unchecked_text(&self) -> &str {
        self.unchecked_or(Self::DEFAULT_UNCHECKED)
    }
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(from = "RawColumnType", into = "RawColumnType")]
pub enum ColumnType {
    Auto,
    Text,
    Number,
    Date,
    Time,
    DateTime,
    Checkbox(CheckboxLabels),
    Choice(Vec<(String, [u8; 3])>),
    MultiChoice(Vec<(String, [u8; 3])>),
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum UnitColumnType {
    Auto,
    Text,
    Number,
    Date,
    Time,
    DateTime,
    Checkbox,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum ConfiguredColumnType {
    Checkbox(CheckboxLabels),
    Choice(Vec<(String, [u8; 3])>),
    MultiChoice(Vec<(String, [u8; 3])>),
}

#[derive(Serialize, Deserialize)]
#[serde(untagged)]
enum RawColumnType {
    Unit(UnitColumnType),
    Configured(ConfiguredColumnType),
}

impl From<RawColumnType> for ColumnType {
    fn from(raw: RawColumnType) -> Self {
        match raw {
            RawColumnType::Unit(unit) => match unit {
                UnitColumnType::Auto => Self::Auto,
                UnitColumnType::Text => Self::Text,
                UnitColumnType::Number => Self::Number,
                UnitColumnType::Date => Self::Date,
                UnitColumnType::Time => Self::Time,
                UnitColumnType::DateTime => Self::DateTime,
                UnitColumnType::Checkbox => Self::Checkbox(CheckboxLabels::default()),
            },
            RawColumnType::Configured(configured) => match configured {
                ConfiguredColumnType::Checkbox(labels) => Self::Checkbox(labels),
                ConfiguredColumnType::Choice(options) => Self::Choice(options),
                ConfiguredColumnType::MultiChoice(options) => Self::MultiChoice(options),
            },
        }
    }
}

impl From<ColumnType> for RawColumnType {
    fn from(kind: ColumnType) -> Self {
        match kind {
            ColumnType::Auto => Self::Unit(UnitColumnType::Auto),
            ColumnType::Text => Self::Unit(UnitColumnType::Text),
            ColumnType::Number => Self::Unit(UnitColumnType::Number),
            ColumnType::Date => Self::Unit(UnitColumnType::Date),
            ColumnType::Time => Self::Unit(UnitColumnType::Time),
            ColumnType::DateTime => Self::Unit(UnitColumnType::DateTime),
            ColumnType::Checkbox(labels) if labels.is_default() => {
                Self::Unit(UnitColumnType::Checkbox)
            }
            ColumnType::Checkbox(labels) => {
                Self::Configured(ConfiguredColumnType::Checkbox(labels))
            }
            ColumnType::Choice(options) => Self::Configured(ConfiguredColumnType::Choice(options)),
            ColumnType::MultiChoice(options) => {
                Self::Configured(ConfiguredColumnType::MultiChoice(options))
            }
        }
    }
}

impl ColumnType {
    pub fn uses_picker(&self) -> bool {
        matches!(
            self,
            Self::Checkbox(_)
                | Self::Date
                | Self::Time
                | Self::DateTime
                | Self::Choice(_)
                | Self::MultiChoice(_)
        )
    }

    pub fn valid(&self) -> bool {
        let valid_label = |label: &str| {
            label.len() <= 256
                && label.trim() == label
                && !label.starts_with(['=', '\''])
                && !label.contains(['\n', '\r', '\t'])
        };
        match self {
            Self::Checkbox(labels) => {
                valid_label(&labels.checked)
                    && valid_label(&labels.unchecked)
                    && labels.checked_text() != labels.unchecked_text()
            }
            Self::Choice(options) | Self::MultiChoice(options) => {
                let allow_comma = matches!(self, Self::Choice(_));
                (1..=32).contains(&options.len())
                    && options.iter().enumerate().all(|(i, (label, _))| {
                        !label.is_empty()
                            && valid_label(label)
                            && (allow_comma || !label.contains([',', '，']))
                            && !options[..i].iter().any(|(other, _)| other == label)
                    })
            }
            _ => true,
        }
    }
}

#[derive(Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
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
}

#[derive(Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct SheetFilter {
    pub condition: FilterCondition,
    pub query: String,
    pub values: BTreeSet<String>,
}

impl SheetFilter {
    pub fn empty(&self) -> bool {
        self.condition.needs_query() && self.query.trim().is_empty() && self.values.is_empty()
    }
}

#[derive(Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct FilterRule {
    pub column: Option<u16>,
    pub filter: SheetFilter,
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct FilterPreset {
    pub name: String,
    pub rules: Vec<FilterRule>,
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Sheet {
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub column_types: BTreeMap<u16, ColumnType>,
    pub rows: u16,
    pub columns: u16,
    pub cells: BTreeMap<u16, Cell>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub column_widths: BTreeMap<u16, u16>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub row_heights: BTreeMap<u16, u16>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub filter_rules: Vec<FilterRule>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub filter_presets: Vec<FilterPreset>,
}

impl Sheet {
    pub const WIDTHS: std::ops::RangeInclusive<u16> = 64..=1200;
    pub const HEIGHTS: std::ops::RangeInclusive<u16> = 30..=600;
    pub const MAX_COLUMNS: u16 = 26;
    pub const MAX_ROWS: u16 = 200;

    pub fn cell_type(&self, key: u16) -> &ColumnType {
        if key < Self::MAX_COLUMNS {
            return &ColumnType::Auto;
        }
        self.column_types.get(&(key % Self::MAX_COLUMNS)).unwrap_or(&ColumnType::Auto)
    }

    pub fn valid(&self) -> bool {
        let valid_rule = |rule: &FilterRule| {
            rule.column.is_none_or(|col| col < self.columns) && !rule.filter.empty()
        };
        self.column_types.iter().all(|(col, kind)| *col < self.columns && kind.valid())
            && (1..=Self::MAX_ROWS).contains(&self.rows)
            && (1..=Self::MAX_COLUMNS).contains(&self.columns)
            && self.column_widths.iter().all(|(c, w)| *c < self.columns && Self::WIDTHS.contains(w))
            && self.row_heights.iter().all(|(r, h)| *r < self.rows && Self::HEIGHTS.contains(h))
            && self.filter_rules.iter().all(valid_rule)
            && self.filter_presets.iter().all(|preset| {
                !preset.name.trim().is_empty() && preset.rules.iter().all(valid_rule)
            })
            && self.cells.keys().all(|key| {
                key / Self::MAX_COLUMNS < self.rows && key % Self::MAX_COLUMNS < self.columns
            })
    }
}

#[derive(Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Cell {
    pub value: String,
    pub bold: bool,
    pub italic: bool,
    pub align: Align,
    pub fill: Fill,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_color: Option<[u8; 3]>,
}

#[derive(Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Align {
    #[default]
    Left,
    Center,
    Right,
}

#[derive(Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Fill {
    #[default]
    None,
    Green,
    Yellow,
    Blue,
    Custom([u8; 3]),
}

pub type CellValues = BTreeMap<u16, String>;

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Edit {
    Create(Note),
    Delete(usize),
    Place(usize, ListPlacement),
    SetRanks(Vec<(usize, usize)>),
    Update(usize, Note),
}

impl GatewayDesktopSettingsClient {
    pub async fn evaluate_memo(&self, values: &CellValues) -> Result<CellValues, String> {
        self.transport.post_json("/v1/desktop/memos/evaluate", &[], values).await
    }

    pub async fn load_memos(&self) -> Result<Notebook, String> {
        self.transport.get_json("/v1/desktop/memos", &[]).await
    }

    pub async fn create_text_memo(&self, text: &str) -> Result<crate::CreatedNote<Note>, String> {
        self.transport
            .post_json("/v1/desktop/memos", &[], &crate::QuickNoteRequest { text: text.to_owned() })
            .await
    }

    /// False means a different change already committed at this revision.
    pub async fn save_memos(&self, changes: &NoteChanges<Edit>) -> Result<bool, String> {
        self.transport.put_json("/v1/desktop/memos", &[], changes).await
    }
}

mod structure;
pub use structure::SheetEdit;
