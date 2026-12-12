use agent_bus as bus;

pub const EDITED: bus::Definition = bus::Definition { r#type: "file.edited" };

#[cfg(test)]
#[path = "event_tests.rs"]
mod event_tests;
