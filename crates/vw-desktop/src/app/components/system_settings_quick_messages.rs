//! 快捷消息设置的宿主借用与动作映射。
use crate::app::{App, Message, message::{SettingsMessage, settings::QuickMessagesMessage}};
use desktop_settings_appearance::quick_messages as domain;
use iced::Element;
pub fn view(app: &App) -> Element<'_, Message> {
    domain::view(&domain::View {
        quick_messages: &app.general_settings.quick_messages,
        desktop_locale: app.general_settings.desktop_locale,
    })
    .map(map_message)
}
fn map_message(action: domain::Message) -> Message {
 use domain::Message as A;
 let action = match action {
 A::Add => QuickMessagesMessage::Add, A::Save => QuickMessagesMessage::Save,
 A::Remove(v) => QuickMessagesMessage::Remove(v), A::MoveUp(v) => QuickMessagesMessage::MoveUp(v), A::MoveDown(v) => QuickMessagesMessage::MoveDown(v),
 A::TextChanged(i,v) => QuickMessagesMessage::TextChanged(i,v), A::GroupChanged(i,v) => QuickMessagesMessage::GroupChanged(i,v), A::KindChanged(i,v) => QuickMessagesMessage::KindChanged(i,v),
 };
 Message::Settings(SettingsMessage::QuickMessages(action))
}
