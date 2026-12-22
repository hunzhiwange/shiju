use crate::{GatewayDesktopSettingsClient, NoteChanges};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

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

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Sheet {
    pub rows: u16,
    pub columns: u16,
    pub cells: BTreeMap<u16, Cell>,
}

impl Sheet {
    pub const MAX_COLUMNS: u16 = 26;
    pub const MAX_ROWS: u16 = 200;

    pub fn valid(&self) -> bool {
        (1..=Self::MAX_ROWS).contains(&self.rows)
            && (1..=Self::MAX_COLUMNS).contains(&self.columns)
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

    /// False means a different change already committed at this revision.
    pub async fn save_memos(&self, changes: &NoteChanges<Edit>) -> Result<bool, String> {
        self.transport.put_json("/v1/desktop/memos", &[], changes).await
    }
}
