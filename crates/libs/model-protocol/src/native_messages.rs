pub fn is_path(path: &str) -> bool {
    matches!(path, "/v1/messages" | "/claude/v1/messages")
}
