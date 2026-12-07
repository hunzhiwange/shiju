//! Presentation preferences shared by task creation and discussion.
use std::{collections::HashMap, fmt};

use desktop_i18n::I18n;
use desktop_ui_controls::system_settings_common::settings_select;
use iced::Element;
use serde_json::Value;
use vw_api_transport::id::{TenantScope, UserId};

pub type PreferenceScope = (String, TenantScope, UserId);

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ComposerMode {
    #[default]
    Simple,
    Advanced,
}

impl ComposerMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Simple => "simple",
            Self::Advanced => "advanced",
        }
    }
}

impl fmt::Display for ComposerMode {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ComposerEntry {
    Create,
    Reply,
}

impl ComposerEntry {
    pub const ALL: [Self; 2] = [Self::Create, Self::Reply];

    pub const fn key(self) -> &'static str {
        match self {
            Self::Create => "task_board_create_composer_mode",
            Self::Reply => "task_board_reply_composer_mode",
        }
    }
}

#[derive(Default)]
pub struct ComposerModes {
    current: [ComposerMode; 2],
    scope: Option<PreferenceScope>,
    previous: HashMap<PreferenceScope, [ComposerMode; 2]>,
}

impl ComposerModes {
    pub(crate) fn from_preferences(cfg: &Value) -> Self {
        let mut modes = Self::default();
        modes.apply_preferences(cfg);
        modes
    }

    pub(crate) fn apply_preferences(&mut self, cfg: &Value) {
        for entry in ComposerEntry::ALL {
            let mode = match cfg.get(entry.key()).and_then(Value::as_str) {
                Some("advanced") => ComposerMode::Advanced,
                _ => ComposerMode::Simple,
            };
            self.set(entry, mode);
        }
    }

    pub fn select_scope(&mut self, scope: PreferenceScope) {
        if self.scope.as_ref() == Some(&scope) {
            return;
        }
        if let Some(previous) = self.scope.replace(scope.clone()) {
            let current = self.previous.remove(&scope).unwrap_or_default();
            self.previous.insert(previous, std::mem::replace(&mut self.current, current));
        }
    }

    pub fn get(&self, entry: ComposerEntry) -> ComposerMode {
        self.current[entry as usize]
    }

    pub fn set(&mut self, entry: ComposerEntry, mode: ComposerMode) -> bool {
        std::mem::replace(&mut self.current[entry as usize], mode) != mode
    }
}

pub fn mode_switch<'a, Message: Clone + 'a>(
    i18n: I18n,
    current: ComposerMode,
    enabled: bool,
    on_change: impl Fn(ComposerMode) -> Message + 'a,
) -> Element<'a, Message> {
    settings_select([ComposerMode::Simple, ComposerMode::Advanced], Some(current), on_change)
        .format_labels(|mode| {
            i18n.__(match mode {
                ComposerMode::Simple => "简洁",
                ComposerMode::Advanced => "高级",
            })
            .to_owned()
        })
        .width(104)
        .height(30.0)
        .disabled(!enabled)
        .into()
}
