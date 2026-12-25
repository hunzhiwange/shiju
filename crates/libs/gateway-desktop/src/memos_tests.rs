use super::*;
use agent_database::GlobalDatabase;
use gateway_desktop_settings::memos::{Body, Note};
use vw_api_transport::id::UserId;

#[test]
fn personal_memos_are_isolated_and_stale_writes_do_not_replace_edits() {
    let home = tempfile::tempdir().unwrap();
    let store = GatewaySettingsStore::new(GlobalDatabase::for_home(home.path()).unwrap()).unwrap();
    let first = TenantScope::default().with_user_id(UserId::new("first").unwrap());
    let second = TenantScope::default().with_user_id(UserId::new("second").unwrap());
    let mut book = read(&store, &first).unwrap();
    book.notes.push(Note {
        placement: Default::default(),
        attachments: vec![],
        title: "出行".into(),
        modified: 1,
        body: Body::Text("带伞".into()),
    });
    let create = NoteChanges { revision: 0, edits: vec![Edit::Create(book.notes[0].clone())] };
    assert!(write(&store, &first, create.clone()).unwrap());
    assert!(write(&store, &first, create).unwrap());
    let stale = NoteChanges { revision: 0, edits: vec![Edit::Delete(0)] };
    assert!(!write(&store, &first, stale).unwrap());
    book.revision = 1;
    assert!(read(&store, &first).unwrap() == book);
    assert!(read(&store, &second).unwrap().notes.is_empty());
    assert!(!apply(&mut book.notes, vec![Edit::Delete(0)]));
    let mut trashed = book.notes[0].placement;
    trashed.trashed = true;
    assert!(apply(&mut book.notes, vec![Edit::Place(0, trashed)]));
    let mut replacement = book.notes[0].clone();
    replacement.placement = Default::default();
    assert!(!apply(&mut book.notes, vec![Edit::Update(0, replacement)]));
    assert!(apply(&mut book.notes, vec![Edit::Place(0, Default::default())]));
    let mut edited = book.notes[0].clone();
    edited.title = "新标题".into();
    let changes = NoteChanges {
        revision: 1,
        edits: vec![
            Edit::Create(book.notes[0].clone()),
            Edit::Update(1, edited.clone()),
            Edit::Place(1, trashed),
            Edit::Delete(1),
        ],
    };
    assert!(write(&store, &first, changes.clone()).unwrap());
    assert!(write(&store, &first, changes).unwrap());
    assert!(read(&store, &first).unwrap().notes == [edited]);
}

#[test]
fn formulas_follow_ranges_dependencies_and_sheet_coordinates() {
    let values = CellValues::from([
        (26, "10".into()),
        (52, "20".into()),
        (27, "=SUM(A2:A3)".into()),
        (28, "=IF($B$2=30,\"Booked\",\"Idea\")".into()),
        (29, "=A3/0".into()),
        (30, "=COUNTIF(A2:A3,\">10\")".into()),
        (31, "=SEQUENCE(2,1)".into()),
    ]);
    let results = calculate(values).unwrap();
    assert_eq!(results[&27], "30");
    assert_eq!(results[&28], "Booked");
    assert_eq!(results[&29], "#DIV/0!");
    assert_eq!(results[&30], "1");
    assert_eq!(results[&57], "2");
    assert!(!results.contains_key(&26));
    assert!(calculate(CellValues::from([(5200, "1".into())])).is_err());
}

#[test]
fn quick_create_text_memo_prepends_text_note_and_rejects_blank_input() {
    let home = tempfile::tempdir().unwrap();
    let store = GatewaySettingsStore::new(GlobalDatabase::for_home(home.path()).unwrap()).unwrap();
    let tenant = TenantScope::default().with_user_id(UserId::new("memo-user").unwrap());

    assert!(create_text(&store, &tenant, "   \n\t ".into()).is_err());

    let first = create_text(&store, &tenant, "第一条摘录".into()).unwrap();
    assert_eq!(first.revision, 1);
    assert!(first.note.title.is_empty());
    assert!(first.note.valid());
    assert!(matches!(&first.note.body, Body::Text(text) if text == "第一条摘录"));

    let second = create_text(&store, &tenant, "第二条摘录".into()).unwrap();
    assert_eq!(second.revision, 2);

    let book = read(&store, &tenant).unwrap();
    assert_eq!(book.revision, 2);
    assert_eq!(book.notes.len(), 2);
    assert!(matches!(&book.notes[0].body, Body::Text(text) if text == "第二条摘录"));
    assert!(matches!(&book.notes[1].body, Body::Text(text) if text == "第一条摘录"));
}
