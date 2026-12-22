use crate::app::Message;
use iced::Task;
use iced::widget::Id;

pub(super) const ID: &str = "task-detail-content";

pub(super) fn row_id(comment_id: &str) -> Id {
    format!("task-detail-comment-row-{comment_id}").into()
}

pub(in crate::app) fn reveal(comment_id: &str, prefer_bottom: bool) -> Task<Message> {
    crate::app::components::reveal_row::reveal(Id::new(ID), row_id(comment_id), prefer_bottom)
}
