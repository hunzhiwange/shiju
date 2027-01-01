pub mod companion;
pub mod editor;
pub mod general;
pub mod headings;
pub mod help;
pub mod quick_messages;

pub mod system_settings_themes;

pub mod general_update;
pub mod quick_messages_update;

pub mod general_message;

#[cfg(test)]
mod desktop_split_02_tests;

#[cfg(test)]
mod desktop_split_16_tests;

#[cfg(test)]
mod host_module_26_tests;

pub mod general_fields;

#[cfg(test)]
mod companion_test_support;

pub mod theme_state;

pub mod general_state;

#[cfg(test)]
pub(crate) static APPEARANCE_TEST_LOCK: std::sync::LazyLock<std::sync::Mutex<()>> =
    std::sync::LazyLock::new(|| std::sync::Mutex::new(()));

#[cfg(test)]
mod host_module_41_tests;

#[cfg(test)]
mod host_module_39_locale_tests;

#[cfg(test)]
mod glass_theme_e2e_tests;
