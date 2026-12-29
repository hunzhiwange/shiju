use super::ParsedChatBlock;
use super::tool_summaries::should_hide_post_explore_tool_block;
use crate::render_cache::ToolBlockRenderMetadata;
use desktop_chat_tools::tools::tool_parse::{
    is_explore_tool, tool_identity_from_raw, tool_name_from_raw,
};
use std::collections::HashMap;
pub fn deduped_tool_last_indices(blocks: &[ParsedChatBlock]) -> HashMap<String, usize> {
    deduped_tool_last_indices_with_metadata(blocks, &[])
}

pub fn deduped_tool_last_indices_with_metadata(
    blocks: &[ParsedChatBlock],
    tool_block_metadata: &[Option<ToolBlockRenderMetadata>],
) -> HashMap<String, usize> {
    let mut tool_last: HashMap<String, usize> = HashMap::new();

    for (block_idx, block) in blocks.iter().enumerate() {
        let ParsedChatBlock::Tool { raw } = block else {
            continue;
        };

        let metadata = tool_block_metadata.get(block_idx).and_then(Option::as_ref);
        let name =
            metadata.and_then(|metadata| metadata.name.clone()).or_else(|| tool_name_from_raw(raw));
        if let Some(name) = name
            && is_explore_tool(&name)
        {
            continue;
        }

        let identity = metadata
            .and_then(|metadata| metadata.identity.clone())
            .or_else(|| tool_identity_from_raw(raw));
        if let Some(identity) = identity {
            tool_last.insert(identity, block_idx);
        }
    }

    tool_last
}

pub enum BodyPart {
    Think {
        block_idx: usize,
        think_idx: usize,
    },
    Tool {
        block_idx: usize,
        tool_idx: usize,
    },
    Text {
        block_idx: usize,
        text_idx: usize,
    },
    Commands(Vec<desktop_chat_tools::tools::types::CommandItem>),
    Explore {
        group_idx: usize,
        items: Vec<desktop_chat_tools::tools::types::ExploreItem>,
        force_running: bool,
        closed: bool,
    },
}

#[derive(Default)]
pub struct BlockPresentation {
    pub show_think: bool,
    pub think_running: bool,
    pub visible_text: bool,
    pub hide_after_explore: bool,
    pub group_command: bool,
}

pub fn assistant_body_sequence(
    blocks: &[ParsedChatBlock],
    metadata: &[Option<ToolBlockRenderMetadata>],
    presentation: &[BlockPresentation],
    text_count: usize,
) -> Vec<BodyPart> {
    use desktop_chat_tools::tools::types::{CommandItem, ExploreItem};
    let last = deduped_tool_last_indices_with_metadata(blocks, metadata);
    let mut result = Vec::new();
    let (mut think_idx, mut tool_idx, mut text_idx, mut group_idx) = (0, 0, 0, 0usize);
    let mut commands = Vec::new();
    let mut explore = Vec::new();
    let mut force_running = false;
    fn flush(result: &mut Vec<BodyPart>, commands: &mut Vec<CommandItem>) {
        result.push(BodyPart::Commands(std::mem::take(commands)));
    }
    fn close(
        result: &mut Vec<BodyPart>,
        group_idx: &mut usize,
        explore: &mut Vec<ExploreItem>,
        force_running: &mut bool,
    ) {
        result.push(BodyPart::Explore {
            group_idx: *group_idx,
            items: std::mem::take(explore),
            force_running: *force_running,
            closed: true,
        });
        *force_running = false;
        *group_idx = group_idx.saturating_add(1);
    }
    for (block_idx, block) in blocks.iter().enumerate() {
        let fallback = BlockPresentation::default();
        let facts = presentation.get(block_idx).unwrap_or(&fallback);
        match block {
            ParsedChatBlock::Think { .. } => {
                if facts.show_think {
                    flush(&mut result, &mut commands);
                    close(&mut result, &mut group_idx, &mut explore, &mut force_running);
                    result.push(BodyPart::Think { block_idx, think_idx });
                } else if facts.think_running {
                    force_running = true;
                }
                think_idx += 1;
            }
            ParsedChatBlock::Tool { raw } => {
                let meta = metadata.get(block_idx).and_then(Option::as_ref);
                let name = meta.and_then(|m| m.name.clone()).or_else(|| tool_name_from_raw(raw));
                let is_explore = name.as_deref().is_some_and(is_explore_tool);
                if is_explore {
                    flush(&mut result, &mut commands);
                    explore.push(ExploreItem { tool_idx, raw: raw.clone() });
                    tool_idx += 1;
                    continue;
                }
                let identity =
                    meta.and_then(|m| m.identity.clone()).or_else(|| tool_identity_from_raw(raw));
                if identity.as_ref().is_some_and(|id| last.get(id).copied() != Some(block_idx)) {
                    tool_idx += 1;
                    continue;
                }
                let had_explore = !explore.is_empty();
                close(&mut result, &mut group_idx, &mut explore, &mut force_running);
                if !(had_explore && should_hide_post_explore_tool_block(raw)) {
                    if facts.group_command {
                        commands.push(CommandItem { tool_idx, raw: raw.clone() });
                    } else {
                        flush(&mut result, &mut commands);
                        result.push(BodyPart::Tool { block_idx, tool_idx });
                    }
                }
                tool_idx += 1;
            }
            ParsedChatBlock::Text { .. } => {
                if !facts.visible_text {
                    continue;
                }
                flush(&mut result, &mut commands);
                if text_idx >= text_count {
                    continue;
                }
                let current = text_idx;
                text_idx += 1;
                let had_explore = !explore.is_empty();
                close(&mut result, &mut group_idx, &mut explore, &mut force_running);
                if !(had_explore && facts.hide_after_explore) {
                    result.push(BodyPart::Text { block_idx, text_idx: current });
                }
            }
        }
    }
    flush(&mut result, &mut commands);
    result.push(BodyPart::Explore { group_idx, items: explore, force_running, closed: false });
    result
}

pub fn count_visible_non_explore_tool_cards(
    blocks: &[ParsedChatBlock],
    tool_block_metadata: &[Option<ToolBlockRenderMetadata>],
    tool_last: &HashMap<String, usize>,
    presentation: &[BlockPresentation],
) -> usize {
    let mut count = 0usize;
    let mut has_pending_explore_group = false;

    for (block_idx, block) in blocks.iter().enumerate() {
        match block {
            ParsedChatBlock::Think { .. } => {
                has_pending_explore_group = false;
            }
            ParsedChatBlock::Tool { raw } => {
                let metadata = tool_block_metadata.get(block_idx).and_then(Option::as_ref);
                let tool_name = metadata
                    .and_then(|metadata| metadata.name.clone())
                    .or_else(|| tool_name_from_raw(raw));
                let Some(tool_name) = tool_name else {
                    continue;
                };

                if is_explore_tool(&tool_name) {
                    has_pending_explore_group = true;
                    continue;
                }

                let identity = metadata
                    .and_then(|metadata| metadata.identity.clone())
                    .or_else(|| tool_identity_from_raw(raw));
                if let Some(identity) = identity
                    && tool_last.get(&identity).copied() != Some(block_idx)
                {
                    continue;
                }

                if has_pending_explore_group && should_hide_post_explore_tool_block(raw) {
                    has_pending_explore_group = false;
                    continue;
                }

                has_pending_explore_group = false;
                count = count.saturating_add(1);
            }
            ParsedChatBlock::Text { .. } => {
                if presentation.get(block_idx).is_some_and(|facts| facts.visible_text) {
                    has_pending_explore_group = false;
                }
            }
        }
    }

    count
}

/// Stop at the nearest user even if its ID has not arrived yet.
pub fn change_card_turn<'a>(
    chat: &[session_ui_types::ChatMessage],
    ids: &'a [Option<String>],
    idx: usize,
) -> Option<&'a str> {
    let start = final_assistant_turn_start(chat, idx)?;
    ids.get(start)?.as_deref().filter(|id| !id.trim().is_empty())
}

pub(super) fn final_assistant_turn_start(
    chat: &[session_ui_types::ChatMessage],
    idx: usize,
) -> Option<usize> {
    use session_ui_types::ChatRole::{Assistant, User};
    if chat.get(idx)?.role != Assistant
        || chat[idx + 1..].iter().take_while(|m| m.role != User).any(|m| m.role == Assistant)
    {
        return None;
    }
    chat[..idx].iter().rposition(|m| m.role == User)
}

use super::render_snapshot::{Action, MessageViewSnapshot};
use config_ui::DesktopLocale;
use desktop_session::knowledge::{Action as KnowledgeAction, Index, ResultSummary, Retrieval};

fn localized(
    locale: DesktopLocale,
    zh: &'static str,
    tw: &'static str,
    en: &'static str,
) -> &'static str {
    match locale {
        DesktopLocale::SimplifiedChinese => zh,
        DesktopLocale::TraditionalChinese => tw,
        DesktopLocale::English => en,
    }
}
pub(super) fn retrieval_label(locale: DesktopLocale, status: &Retrieval) -> &'static str {
    match status {
        Retrieval::Failed => {
            localized(locale, "知识库检索失败", "知識庫檢索失敗", "Knowledge search failed")
        }
        Retrieval::NoMatch => {
            localized(locale, "知识库无匹配资料", "知識庫無符合的資料", "No matching sources")
        }
    }
}
pub(super) fn knowledge_view<'a, M: Clone + 'static>(
    app: &MessageViewSnapshot<'a, M>,
    id: Option<&str>,
    live: bool,
) -> Option<iced::Element<'a, M>> {
    use iced::widget::{column, text};
    let (ctx, cache, request) = app.knowledge.as_ref()?;
    let cache = *cache;
    let session = cache.get(ctx)?;
    let (answer_id, answer) = id
        .and_then(|id| session.answers.get(id).map(|answer| (id, answer)))
        .or_else(|| if live { session.live((*request)?) } else { None })?;
    let l = |zh, tw, en| localized(app.desktop_locale, zh, tw, en);
    let mut body = column![].spacing(4);
    if let Some(status) = &answer.status {
        body = body.push(text(retrieval_label(app.desktop_locale, status)).size(13));
    }
    if !answer.sources.is_empty() {
        let i18n = desktop_i18n::I18n::new(app.desktop_locale);
        let sources = super::knowledge_sources::card(i18n, answer_id, &answer.sources, |op| {
            (app.emit)(Action::Knowledge(KnowledgeAction(ctx.clone(), op)))
        });
        body = body.push(sources);
    }
    let status = |s: &Index| match s {
        Index::Queued => l("排队中", "排隊中", "Queued"),
        Index::Running => l("索引中", "索引中", "Indexing"),
        Index::Completed => l("索引完成", "索引完成", "Indexed"),
        Index::Failed => l("索引失败", "索引失敗", "Indexing failed"),
    };
    for result in answer.results.values() {
        let failed = l("失败", "失敗", "Failed");
        let summary = match result {
            ResultSummary::Import { queued, failed: n, uncertain } => {
                let outcome = if *uncertain {
                    let label = l("失败或未确认", "失敗或未確認", "Failed or unconfirmed");
                    let hint = l("请先核对文档", "請先核對文件", "Check documents before retrying");
                    format!("{label} {n} · {hint}")
                } else {
                    format!("{failed} {n}")
                };
                format!("{} {queued} · {outcome}", l("导入已入队", "匯入已排隊", "Imports queued"))
            }
            ResultSummary::Reindex { success, failed: n, skipped, remaining } => format!(
                "{} {success} · {failed} {n} · {} {skipped} · {} {remaining}",
                l("重建成功", "重建成功", "Rebuilt"),
                l("跳过", "略過", "Skipped"),
                l("剩余", "剩餘", "Remaining")
            ),
            ResultSummary::Document(s) => status(s).into(),
        };
        body = body.push(text(summary).size(13));
    }
    for job in &answer.jobs {
        if let Some(s) = session.jobs.get(job) {
            let label = if session.unavailable.contains(job) {
                l("无法查询索引任务", "無法查詢索引工作", "Index job unavailable")
            } else {
                status(s)
            };
            body = body.push(text(format!("{label} · {job}")).size(13));
        }
    }
    Some(body.into())
}

/// Only the active request may temporarily use the uncommitted tail user row.
pub fn collaboration_row(
    users: impl Iterator<Item = bool>,
    ids: &[Option<String>],
    turn: &str,
    active: bool,
) -> Option<usize> {
    let mut tail = None;
    for (idx, _) in users.enumerate().filter(|(_, user)| *user) {
        let id = ids.get(idx).and_then(Option::as_deref);
        if id == Some(turn) {
            return Some(idx);
        }
        tail = (active && id.is_none()).then_some(idx);
    }
    tail
}
