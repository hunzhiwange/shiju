use std::collections::VecDeque;
use std::io;
use std::sync::Mutex;

#[derive(Clone)]
pub struct PendingLink {
    pub id: u64,
    pub url: String,
}

#[derive(Default)]
struct Inbox {
    next_id: u64,
    pending: VecDeque<PendingLink>,
    notify: bool,
}

static INBOX: Mutex<Inbox> = Mutex::new(Inbox {
    next_id: 0,
    pending: VecDeque::new(),
    notify: false,
});

impl Inbox {
    fn receive(&mut self, url: &str) -> io::Result<()> {
        if url.len() > 16 * 1024 || url.chars().any(char::is_control) {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "启动链接无效"));
        }
        if self.pending.iter().any(|link| link.url == url) {
            return Ok(());
        }
        let id = self.next_id.checked_add(1).ok_or_else(|| io::Error::other("链接编号已耗尽"))?;
        self.next_id = id;
        self.pending.push_back(PendingLink { id, url: url.to_owned() });
        self.notify = true;
        Ok(())
    }

    fn acknowledge(&mut self, id: u64) -> bool {
        let Some(index) = self.pending.iter().position(|link| link.id == id) else { return false };
        self.pending.remove(index);
        true
    }
}

pub fn receive_arguments(args: &[String]) -> io::Result<bool> {
    let mut inbox = INBOX.lock().map_err(|_| io::Error::other("链接队列不可用"))?;
    let mut unsupported = false;
    for arg in args {
        if arg.starts_with("ccswitch://") || arg.starts_with("shiju://") {
            let supported = crate::session_link_id(arg).is_some() || reqwest::Url::parse(arg).is_ok_and(|url| {
                url.query_pairs().any(|(key, value)| {
                    key == "resource" && matches!(value.as_ref(), "provider" | "mcp")
                })
            });
            if supported {
                inbox.receive(arg)?;
            } else {
                unsupported = true;
            }
        } else if !arg.starts_with("-psn_") {
            unsupported = true;
        }
    }
    Ok(unsupported)
}

pub fn pending() -> io::Result<Vec<PendingLink>> {
    let inbox = INBOX.lock().map_err(|_| io::Error::other("链接队列不可用"))?;
    Ok(inbox.pending.iter().cloned().collect())
}

pub fn acknowledge(id: u64) -> io::Result<bool> {
    let mut inbox = INBOX.lock().map_err(|_| io::Error::other("链接队列不可用"))?;
    Ok(inbox.acknowledge(id))
}

pub fn take_notification() -> bool {
    INBOX.lock().map(|mut inbox| std::mem::take(&mut inbox.notify)).unwrap_or(false)
}

#[path = "deep_links_macos.rs"]
mod native;
pub use native::{
    install_application_delegate_handlers, install_url_handler, set_dock_menu_locale,
    take_reopen_request,
};

#[cfg(test)]
#[path = "desktop_integration_38_tests.rs"]
mod tests;
