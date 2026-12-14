#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PromptAttachmentKind {
    File,
    PastedText,
    Image,
    Resource,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PromptAttachment {
    pub id: usize,
    pub kind: PromptAttachmentKind,
    pub label: String,
    pub media_type: Option<String>,
    pub uri: Option<String>,
    pub text: Option<String>,
    pub bytes: Vec<u8>,
}
