use serde::{Deserialize, Serialize};

/// A patch replaces only the listed projects' ordered panel tabs. An empty list clears a project.
pub const PROJECT_RESOURCE_TABS_PREF_KEY: &str = "project_resource_tabs";

#[derive(Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ProjectResourceTab {
    New,
    Browser { url: url::Url },
    Terminal,
    Usage,
    File { path: String },
}

impl ProjectResourceTab {
    pub fn from_preference(value: &serde_json::Value) -> Option<Self> {
        Self::deserialize(value).ok()?.sanitized()
    }

    /// Only persist navigation targets, even when an older client supplies extra fields.
    pub fn sanitized(self) -> Option<Self> {
        match self {
            Self::Browser { mut url } => {
                if !matches!(url.scheme(), "http" | "https")
                    || !url.has_host()
                    || !url.username().is_empty()
                    || url.password().is_some()
                {
                    return None;
                }
                url.set_query(None);
                url.set_fragment(None);
                Some(Self::Browser { url })
            }
            Self::File { ref path }
                if path.contains(['\0', '\\'])
                    || path.as_bytes().get(1) == Some(&b':')
                    || path.split('/').any(|part| matches!(part, "" | "." | "..")) =>
            {
                None
            }
            tab => Some(tab),
        }
    }
}
