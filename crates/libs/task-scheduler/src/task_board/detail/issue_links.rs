use anyhow::{Context, Result, ensure};
use vw_api_agent_scheduler::AgentSchedulerTaskIssueLink as IssueLink;

use super::{StoredAgentTask, TaskId, deleted};

const MAX_ISSUE_LINKS: usize = 100;

pub(super) fn add(
    links: &mut Vec<IssueLink>,
    source: &TaskId,
    link: IssueLink,
    load_task: &mut dyn FnMut(&TaskId) -> Result<Option<StoredAgentTask>>,
) -> Result<()> {
    let link = match link {
        IssueLink::Task { task_id, project_id } => {
            let target = TaskId::new(task_id)?;
            ensure!(project_id.is_some() || &target != source, "a task cannot link to itself");
            ensure!(
                load_task(&target)?.is_some_and(|task| !deleted(&task)),
                "linked task is unavailable"
            );
            IssueLink::Task { task_id: target.as_str().to_owned(), project_id }
        }
        IssueLink::Web { url, title, note } => {
            let url = url.trim();
            ensure!(url.len() <= 2048 && !url.chars().any(char::is_control), "invalid webpage URL");
            let url = url::Url::parse(url).context("expected an HTTP or HTTPS webpage URL")?;
            ensure!(url.as_str().len() <= 2048, "webpage URL is too long");
            ensure!(
                matches!(url.scheme(), "http" | "https")
                    && url.host_str().is_some()
                    && url.username().is_empty()
                    && url.password().is_none(),
                "expected an HTTP or HTTPS webpage URL without credentials"
            );
            let title = title.trim();
            ensure!(
                !title.is_empty()
                    && title.chars().count() <= 120
                    && !title.chars().any(char::is_control),
                "link text must contain 1 to 120 characters"
            );
            let note = note.trim();
            ensure!(
                note.chars().count() <= 1000
                    && !note.chars().any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t')),
                "link note must contain at most 1000 characters"
            );
            IssueLink::Web { url: url.into(), title: title.to_owned(), note: note.to_owned() }
        }
    };

    if links.contains(&link) {
        return Ok(());
    }
    if let IssueLink::Web { url, .. } = &link {
        ensure!(
            !links.iter().any(
                |existing| matches!(existing, IssueLink::Web { url: other, .. } if other == url)
            ),
            "webpage is already linked"
        );
    }
    ensure!(links.len() < MAX_ISSUE_LINKS, "task issue link limit reached");
    links.push(link);
    Ok(())
}
