use desktop_i18n::I18n;
use iced::Subscription;
use iced::futures::channel::mpsc;
use iced::widget::{button, text, text_editor};
use iced::{Element, Length};
use std::sync::Mutex;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoteTarget {
    Memo,
    Sticky,
}

#[derive(Clone)]
pub struct NoteRequest {
    pub target: NoteTarget,
    pub text: String,
}

impl std::fmt::Debug for NoteRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NoteRequest").field("target", &self.target).finish_non_exhaustive()
    }
}

// All windows share the app's notebooks. Local widget messages (including those
// inside nested overlays) need only close their own menu.
static REQUESTS: Mutex<Option<mpsc::UnboundedSender<NoteRequest>>> = Mutex::new(None);

pub fn note_requests() -> Subscription<NoteRequest> {
    Subscription::run(request_stream)
}

fn request_stream() -> mpsc::UnboundedReceiver<NoteRequest> {
    let (tx, rx) = mpsc::unbounded();
    *REQUESTS.lock().expect("note request sender") = Some(tx);
    rx
}

impl NoteTarget {
    pub const ALL: [Self; 2] = [Self::Memo, Self::Sticky];

    pub fn editor_action(self) -> &'static str {
        match self {
            Self::Memo => "app.add_to_memos",
            Self::Sticky => "app.add_to_stickies",
        }
    }

    pub fn from_editor_action(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|target| target.editor_action() == id)
    }

    pub fn label(self, i18n: I18n) -> &'static str {
        match self {
            Self::Memo => i18n.__("添加到备忘录"),
            Self::Sticky => i18n.__("添加到便签"),
        }
    }

    pub fn submit(self, text: String) {
        if text.trim().is_empty() {
            return;
        }
        if let Some(sender) = REQUESTS.lock().expect("note request sender").as_ref() {
            let _ = sender.unbounded_send(NoteRequest { target: self, text });
        }
    }
}

pub fn editor_note_text(content: &text_editor::Content) -> String {
    content.selection().filter(|s| !s.is_empty()).unwrap_or_else(|| content.text())
}

pub fn note_items<'a, Message: Clone + 'a>(
    i18n: I18n,
    close: Message,
    source: impl Fn() -> String + 'a,
) -> [Element<'a, Message>; 2] {
    let source = std::rc::Rc::new(source);
    NoteTarget::ALL.map(|target| {
        let close = close.clone();
        let source = source.clone();
        button(text(target.label(i18n)).size(12))
            .padding([5, 9])
            .width(Length::Fill)
            .style(super::menu_button_style)
            .on_press_with(move || {
                target.submit(source());
                close.clone()
            })
            .into()
    })
}

#[cfg(test)]
#[path = "notes_tests.rs"]
mod tests;
