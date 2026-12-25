use super::*;
use agent_database::GlobalDatabase;
use gateway_desktop_settings::stickies::{BoardPosition, Folder, Ink, Note, Paper, Shape};
use vw_api_transport::id::UserId;

#[test]
fn personal_boards_support_safe_retries_and_reject_stale_edits() {
    let home = tempfile::tempdir().unwrap();
    let store = GatewaySettingsStore::new(GlobalDatabase::for_home(home.path()).unwrap()).unwrap();
    let first = TenantScope::default().with_user_id(UserId::new("first").unwrap());
    let second = TenantScope::default().with_user_id(UserId::new("second").unwrap());
    let mut board = read(&store, &first).unwrap();
    board.notes.push(Note {
        attachments: vec![],
        text: "周六\n带相机".into(),
        modified: 2,
        created: 1,
        shape: Shape::Grid,
        ink: Ink::Blue,
        reminder: None,
        paper: Paper::Mint,
        pinned: true,
        folder: Folder::Board,
        position: None,
    });
    let create = NoteChanges { revision: 0, edits: vec![Edit::Create(board.notes[0].clone())] };
    assert!(write(&store, &first, create.clone()).unwrap());
    assert!(write(&store, &first, create).unwrap());
    let stale = NoteChanges { revision: 0, edits: vec![Edit::Delete(0)] };
    assert!(!write(&store, &first, stale).unwrap());
    board.revision = 1;
    assert!(read(&store, &first).unwrap() == board);
    assert!(read(&store, &second).unwrap().notes.is_empty());
    let invalid =
        NoteChanges { revision: 1, edits: vec![Edit::Move(0, Folder::Archive), Edit::Delete(0)] };
    assert!(write(&store, &first, invalid).is_err());
    assert!(read(&store, &first).unwrap() == board);
    board.notes[0].position =
        Some(BoardPosition { x: -180, y: i64::from(u32::MAX) + 240, layer: 1 });
    let place = NoteChanges { revision: 1, edits: vec![Edit::Update(0, board.notes[0].clone())] };
    assert!(write(&store, &first, place).unwrap());
    board.revision += 1;
    assert!(read(&store, &first).unwrap() == board);
    let delete =
        NoteChanges { revision: 2, edits: vec![Edit::Move(0, Folder::Trash), Edit::Delete(0)] };
    assert!(write(&store, &first, delete.clone()).unwrap());
    assert!(write(&store, &first, delete).unwrap());
    assert!(read(&store, &first).unwrap().notes.is_empty());
}

#[test]
fn quick_create_sticky_note_prepends_to_board_and_cycles_paper() {
    let home = tempfile::tempdir().unwrap();
    let store = GatewaySettingsStore::new(GlobalDatabase::for_home(home.path()).unwrap()).unwrap();
    let tenant = TenantScope::default().with_user_id(UserId::new("sticky-user").unwrap());

    assert!(create_note(&store, &tenant, "   ".into()).is_err());

    let first = create_note(&store, &tenant, "便签一".into()).unwrap();
    assert_eq!(first.revision, 1);
    assert_eq!(first.note.text, "便签一");
    assert_eq!(first.note.folder, Folder::Board);
    assert_eq!(first.note.paper, Paper::Lemon);

    let second = create_note(&store, &tenant, "便签二".into()).unwrap();
    assert_eq!(second.revision, 2);
    assert_eq!(second.note.paper, Paper::Rose);

    let board = read(&store, &tenant).unwrap();
    assert_eq!(board.revision, 2);
    assert_eq!(board.notes.len(), 2);
    assert_eq!(board.notes[0].text, "便签二");
    assert_eq!(board.notes[1].text, "便签一");
}
