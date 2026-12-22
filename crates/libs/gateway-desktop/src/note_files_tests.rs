use super::*;
use agent_database::GlobalDatabase;
use gateway_desktop_settings::{
    NoteChanges,
    stickies::{Edit, Note},
};
use vw_api_transport::id::UserId;

#[test]
fn files_are_private_and_survive_until_the_last_copy_is_unlinked() {
    let home = tempfile::tempdir().unwrap();
    let store = GatewaySettingsStore::new(GlobalDatabase::for_home(home.path()).unwrap()).unwrap();
    let user = TenantScope::default().with_user_id(UserId::new("alice").unwrap());
    let other = TenantScope::default().with_user_id(UserId::new("bob").unwrap());
    let ns = collection("stickies").unwrap();
    let file = save(&store, &user, ns, "照片.png".into(), b"image").unwrap();
    assert!(save(&store, &user, ns, "../bad".into(), b"").is_err());
    assert!(load(&store, &other, ns, &file.id).is_err());
    assert!(load(&store, &user, collection("memos").unwrap(), &file.id).is_err());
    let mut note = Note { attachments: vec![file.clone()], ..Note::default() };
    let write = |owner: &TenantScope, revision, edits| {
        super::super::stickies::write(&store, owner, NoteChanges { revision, edits })
    };
    assert!(write(&other, 0, vec![Edit::Create(note.clone())]).is_err());
    assert!(write(&user, 0, vec![Edit::Create(note.clone()), Edit::Create(note.clone())]).unwrap());
    note.attachments.clear();
    assert!(write(&user, 1, vec![Edit::Update(0, note.clone())]).unwrap());
    assert_eq!(load(&store, &user, ns, &file.id).unwrap(), b"image");
    assert!(write(&user, 2, vec![Edit::Update(1, note)]).unwrap());
    assert!(load(&store, &user, ns, &file.id).is_err());
}
