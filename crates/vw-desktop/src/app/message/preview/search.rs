//! 处理预览内容搜索，维护匹配结果、当前位置和搜索输入状态。

use super::PreviewMessage;
use crate::app::{App, Message};
use iced::Task;

pub fn update(_app: &mut App, _message: PreviewMessage) -> Task<Message> {
    Task::none()
}
