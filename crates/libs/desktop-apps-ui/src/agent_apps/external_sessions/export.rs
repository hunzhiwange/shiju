use gateway_external_session::AgentAppsReadError;
#[cfg(not(target_arch = "wasm32"))]
use std::path::PathBuf;
use super::{Event as ParentEvent, message, reader};
use desktop_ui_controls::system_settings_common::*;
use super::Event as Message;
use crate::{Connection, Notice, error as notify_error, success as notify_success};
use iced::{Element, Task, widget::{button, row, text}};
use vw_api_external_session::*;

fn msg(event: Event) -> Message { message(ParentEvent::Export(event)) }

pub(super) fn update(state: &mut super::State, connection: &Connection, notice: &mut Option<Notice>, event: Event) -> Task<Message> {
    let Some(scope) = reader::current_scope(state, connection) else { return Task::none(); };

    let Some(reader) = &mut state.reader else { return Task::none(); };
    match event {
        Event::Start(destination, single) => {
            if reader.exporting { return Task::none(); }
            if !state.page.as_ref().is_some_and(|page| page.sessions.iter().any(|session|
                session.identity == reader.identity && session.capabilities.export_markdown)) {
                return notify_error(notice, "当前会话不支持 Markdown 导出");
            }
            let turn_key = if single {
                let Some(turn) = reader.turns.get(reader.active) else { return Task::none(); };
                Some(turn.turn_id.clone())
            } else { None };
            let client = connection.client.clone();
            let request = SessionMarkdownRequest { identity: reader.identity.clone(), turn_key,
                include_thinking: false };
            let token = connection.token.clone();
            reader.exporting = true;
            Task::perform(async move {
                msg(Event::Loaded(scope, destination, gateway_external_session::GatewayExternalSessionClient::new(client.transport().clone()).external_session_markdown(&request, &token).await))
            }, |message| message)
        }
        Event::Loaded(other, destination, result) => {
            if other != scope || !reader.exporting { return Task::none(); }
            let response = match result {
                Ok(response) => response,
                Err(error) => {
                    reader.exporting = false;
                    return notify_error(notice, super::request_error("Markdown 获取", &error));
                }
            };
            match destination {
                Destination::Clipboard => {
                    reader.exporting = false;
                    Task::batch([iced::clipboard::write(response.markdown), notify_success(notice, "已复制 Markdown")])
                }
                #[cfg(not(target_arch = "wasm32"))]
                Destination::File => Task::perform(async move {
                    let selected = rfd::AsyncFileDialog::new().add_filter("Markdown", &["md"])
                        .set_file_name("session.md").save_file().await;
                    msg(Event::Selected(scope, response.markdown, selected.map(|file| file.path().to_owned())))
                }, |message| message),
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        Event::Selected(other, markdown, path) => {
            if other != scope || !reader.exporting { return Task::none(); }
            let Some(path) = path else { reader.exporting = false; return Task::none(); };
            Task::perform(async move {
                msg(Event::Saved(scope, tokio::fs::write(path, markdown).await.is_ok()))
            }, |message| message)
        }
        #[cfg(not(target_arch = "wasm32"))]
        Event::Saved(other, success) => {
            if other != scope || !reader.exporting { return Task::none(); }
            reader.exporting = false;
            if success { notify_success(notice, "Markdown 已保存") }
            else { notify_error(notice, "Markdown 保存失败，请检查目标目录权限与磁盘空间后重试") }
        }
    }
}

pub(super) fn controls<'a>(i18n: desktop_i18n::I18n, state: &super::State, reader: &reader::State) -> Element<'a, Message> {
    let enabled = !reader.exporting && state.page.as_ref().is_some_and(|page|
        page.sessions.iter().any(|s| s.identity == reader.identity && s.capabilities.export_markdown));
    let mut controls = row![].spacing(8);
    for (label, destination, single) in [
        (i18n.__("复制本轮 Markdown"), Destination::Clipboard, true),
        (i18n.__("复制整段 Markdown"), Destination::Clipboard, false),
        #[cfg(not(target_arch = "wasm32"))]
        (i18n.__("导出本轮 Markdown"), Destination::File, true),
        #[cfg(not(target_arch = "wasm32"))]
        (i18n.__("导出整段 Markdown"), Destination::File, false),
    ] {
        controls = controls.push(button(text(i18n.__(label))).padding([8, 12]).style(rounded_action_btn_style)
            .on_press_maybe((enabled && (!single || reader.turns.get(reader.active).is_some()))
                .then(|| msg(Event::Start(destination, single)))));
    }
    controls.wrap().into()
}

#[derive(Clone, Copy, Debug)]
pub enum Destination {
    Clipboard,
    #[cfg(not(target_arch = "wasm32"))]
    File,
}
#[derive(Clone, Debug)]
pub enum Event {
    Start(Destination, bool),
    Loaded(reader::Scope, Destination, Result<SessionMarkdownResponse, AgentAppsReadError>),
    #[cfg(not(target_arch = "wasm32"))]
    Selected(reader::Scope, String, Option<PathBuf>),
    #[cfg(not(target_arch = "wasm32"))]
    Saved(reader::Scope, bool),
}
