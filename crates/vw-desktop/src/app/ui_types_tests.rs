#[test]
fn global_messages_exclude_removed_design_domain() {
    assert!(!include_str!("message/mod.rs").contains(concat!("Design", "Message")));
}

#[test]
fn message_enum_size_stays_within_64_bytes() {
    let size = std::mem::size_of::<super::Message>();
    assert!(size <= 64, "vw_desktop::app::Message grew to {size} bytes (budget <= 64 bytes)");
}
