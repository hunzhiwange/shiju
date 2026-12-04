use serde::{Deserialize, Serialize};
use vw_api_transport::{DEFAULT_USER_ID, UserId};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProjectVisibility {
    #[default]
    All,
    Members,
}

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectAccess {
    pub visibility: ProjectVisibility,
    pub owner: Option<UserId>,
    pub members: Vec<UserId>,
}

impl ProjectAccess {
    /// Only call with the identity resolved by the gateway's credential middleware.
    pub fn allows(&self, user: &UserId) -> bool {
        self.visibility == ProjectVisibility::All
            || (user.as_ref() != DEFAULT_USER_ID
                && (self.owner.as_ref() == Some(user) || self.members.contains(user)))
    }

    pub fn can_manage(&self, user: &UserId) -> bool {
        user.as_ref() != DEFAULT_USER_ID && self.owner.as_ref().is_none_or(|owner| owner == user)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateProjectAccessRequest {
    pub expected: ProjectAccess,
    pub visibility: ProjectVisibility,
    pub members: Vec<UserId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectAccessResponse {
    pub access: ProjectAccess,
    pub user: UserId,
    pub can_manage: bool,
}
