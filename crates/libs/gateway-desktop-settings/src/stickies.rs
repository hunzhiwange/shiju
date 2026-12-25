use crate::{GatewayDesktopSettingsClient, NoteChanges};
use serde::{Deserialize, Serialize};

#[derive(Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Board {
    pub revision: u64,
    pub notes: Vec<Note>,
}

#[derive(Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Note {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attachments: Vec<crate::note_files::Attachment>,
    pub text: String,
    pub paper: Paper,
    #[serde(default)]
    pub shape: Shape,
    #[serde(default)]
    pub ink: Ink,
    #[serde(default)]
    pub created: i64,
    #[serde(default)]
    pub reminder: Option<i64>,
    pub pinned: bool,
    pub folder: Folder,
    pub modified: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub position: Option<BoardPosition>,
}

#[derive(Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub struct BoardPosition {
    pub x: i64,
    pub y: i64,
    pub layer: u64,
}

#[derive(Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Paper {
    #[default]
    Lemon,
    Rose,
    Sky,
    Peach,
    Mint,
    Ivory,
    Butter,
    Coral,
    Lime,
    Blue,
    Lilac,
    Gray,
}

impl Paper {
    pub const CYCLE: [Self; 12] = [
        Self::Lemon,
        Self::Rose,
        Self::Sky,
        Self::Peach,
        Self::Mint,
        Self::Ivory,
        Self::Butter,
        Self::Coral,
        Self::Blue,
        Self::Lime,
        Self::Lilac,
        Self::Gray,
    ];

    pub fn cycle(index: usize) -> Self {
        Self::CYCLE[index % Self::CYCLE.len()]
    }
}

#[derive(Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Ink {
    #[default]
    Graphite,
    Black,
    Blue,
    Red,
    Green,
    Sepia,
}

#[derive(Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Shape {
    #[default]
    Soft,
    Ruffled,
    Creased,
    Peeled,
    Taped,
    Clipped,
    Round,
    Torn,
    Bookmark,
    Grid,
    Pad,
    Ruled,
    Double,
    Adhesive,
    Crumpled,
    Glass,
}

#[derive(Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Folder {
    #[default]
    Board,
    Archive,
    Trash,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Edit {
    Create(Note),
    Delete(usize),
    Update(usize, Note),
    Move(usize, Folder),
}

impl GatewayDesktopSettingsClient {
    pub async fn load_stickies(&self) -> Result<Board, String> {
        self.transport.get_json("/v1/desktop/stickies", &[]).await
    }

    pub async fn create_sticky(&self, text: &str) -> Result<crate::CreatedNote<Note>, String> {
        self.transport
            .post_json(
                "/v1/desktop/stickies",
                &[],
                &crate::QuickNoteRequest { text: text.to_owned() },
            )
            .await
    }

    /// False means a different change already committed at this revision.
    pub async fn save_stickies(&self, changes: &NoteChanges<Edit>) -> Result<bool, String> {
        self.transport.put_json("/v1/desktop/stickies", &[], changes).await
    }
}
