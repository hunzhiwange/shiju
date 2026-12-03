use super::{App, Comment, Element, I18n, Message, Task, thread};
use iced::advanced::widget::Tree;
use iced::widget::keyed_column;
use vw_api_transport::common::TimestampMs;

#[test]
fn discussion_keeps_its_widget_tag_when_toggled_in_the_timeline() {
    let (mut app, _) = App::new();
    let i18n = I18n::new(app.general_settings.desktop_locale);
    let task = Task::new(20);
    let comment = Comment {
        id: "comment-1".into(),
        reply_to: None,
        author: "author".into(),
        body: "讨论内容".into(),
        created_at_ms: TimestampMs(1),
        attachments: Vec::new(),
        file_ids: Vec::new(),
        agent_turn: None,
        resolved_at_ms: None,
        edited_at_ms: None,
        deleted: false,
        can_manage: false,
        reactions: Vec::new(),
    };
    let mut tree = Tree::empty();

    for collapsed in [false, true, false] {
        let state = &mut app.task_board.detail.collapsed_comment_threads;
        if collapsed {
            state.insert(comment.id.clone());
        } else {
            state.remove(&comment.id);
        }

        let entry = thread(&app, i18n, &task, &comment, &[]);
        let expected_tag = entry.as_widget().tag();
        let timeline: Element<'_, Message> = keyed_column([(1, entry)]).into();
        tree.diff(timeline.as_widget());
        assert_eq!(tree.children[0].tag, expected_tag, "collapsed={collapsed}");
    }
}
