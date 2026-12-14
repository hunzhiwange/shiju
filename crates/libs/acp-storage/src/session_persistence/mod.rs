mod index;
mod parse;
mod repository;
mod serialize;

#[cfg(test)]
#[path = "tests.rs"]
mod tests;

pub use index::{
    SESSION_INDEX_SCHEMA, SessionIndex, SessionIndexEntry, load_or_rebuild_session_index,
    read_session_index, rebuild_session_index, session_index_path, to_session_index_entry,
    write_session_index,
};
pub use parse::parse_session_record;
pub use repository::{
    DEFAULT_HISTORY_LIMIT, FindSessionByDirectoryWalkOptions, FindSessionOptions,
    SessionRepositoryError, SessionRepositoryResult, absolute_path, close_session, retire_inactive_session,
    find_git_repository_root, find_session, find_session_by_directory_walk, iso_now, list_sessions,
    list_sessions_for_agent, normalize_name, resolve_session_record, write_session_record,
};
pub use serialize::serialize_session_record_for_disk;
