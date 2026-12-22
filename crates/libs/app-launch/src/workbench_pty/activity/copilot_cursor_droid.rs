pub(super) fn detect(
    app_id: &str,
    snapshot: &super::Snapshot<'_>,
) -> Option<super::ProgramStatus> {
    let _ = (app_id, snapshot);
    None
}
