use serde::{Deserialize, Serialize};
use std::fmt;

macro_rules! string_id {
    ($name:ident) => {
        #[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
        #[serde(transparent)]
        pub struct $name(pub String);

        impl From<String> for $name {
            fn from(value: String) -> Self {
                Self(value)
            }
        }

        impl From<&str> for $name {
            fn from(value: &str) -> Self {
                Self(value.to_owned())
            }
        }

        impl AsRef<str> for $name {
            fn as_ref(&self) -> &str {
                &self.0
            }
        }
    };
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IdValidationError {
    field_name: &'static str,
}

impl IdValidationError {
    fn new(field_name: &'static str) -> Self {
        Self { field_name }
    }
}

impl fmt::Display for IdValidationError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{} must not be empty", self.field_name)
    }
}

impl std::error::Error for IdValidationError {}

macro_rules! validated_string_id {
    ($name:ident, $field_name:literal) => {
        #[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize)]
        #[serde(transparent)]
        pub struct $name(String);

        impl $name {
            pub fn new(value: impl Into<String>) -> Result<Self, IdValidationError> {
                let value = value.into();
                if value.trim().is_empty() {
                    return Err(IdValidationError::new($field_name));
                }
                Ok(Self(value))
            }
        }

        impl AsRef<str> for $name {
            fn as_ref(&self) -> &str {
                &self.0
            }
        }

        impl<'de> Deserialize<'de> for $name {
            fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
            where
                D: serde::Deserializer<'de>,
            {
                let value = String::deserialize(deserializer)?;
                Self::new(value).map_err(serde::de::Error::custom)
            }
        }
    };
}

validated_string_id!(PlatformId, "platform id");
validated_string_id!(CompanyId, "company id");
validated_string_id!(UserId, "user id");

impl Default for UserId {
    fn default() -> Self {
        Self(DEFAULT_USER_ID.to_owned())
    }
}

pub const DEFAULT_PLATFORM_ID: &str = "10000";
pub const DEFAULT_COMPANY_ID: &str = "100000000";
pub const PLATFORM_ID_HEADER: &str = "X-Platform-ID";
pub const COMPANY_ID_HEADER: &str = "X-Company-ID";
pub const DEFAULT_USER_ID: &str = "0";
pub const USER_ID_HEADER: &str = "X-User-ID";

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct TenantScope {
    platform_id: PlatformId,
    company_id: CompanyId,
    #[serde(skip)]
    user_id: UserId,
}

impl TenantScope {
    pub fn new(
        platform_id: impl Into<String>,
        company_id: impl Into<String>,
    ) -> Result<Self, IdValidationError> {
        Ok(Self {
            platform_id: PlatformId::new(platform_id)?,
            company_id: CompanyId::new(company_id)?,
            user_id: UserId::default(),
        })
    }

    pub fn platform_id(&self) -> &PlatformId {
        &self.platform_id
    }

    pub fn company_id(&self) -> &CompanyId {
        &self.company_id
    }

    pub fn with_user_id(mut self, user_id: UserId) -> Self {
        self.user_id = user_id;
        self
    }

    pub fn user_id(&self) -> &UserId {
        &self.user_id
    }
}

impl Default for TenantScope {
    fn default() -> Self {
        Self {
            platform_id: PlatformId(DEFAULT_PLATFORM_ID.to_owned()),
            company_id: CompanyId(DEFAULT_COMPANY_ID.to_owned()),
            user_id: UserId::default(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ProjectScope {
    #[serde(flatten)]
    tenant_scope: TenantScope,
    #[serde(deserialize_with = "deserialize_non_empty_project_id")]
    project_id: ProjectId,
}

impl ProjectScope {
    pub fn new(
        tenant_scope: TenantScope,
        project_id: ProjectId,
    ) -> Result<Self, IdValidationError> {
        if project_id.as_ref().trim().is_empty() {
            return Err(IdValidationError::new("project id"));
        }
        Ok(Self { tenant_scope, project_id })
    }

    pub fn for_default_tenant(project_id: ProjectId) -> Result<Self, IdValidationError> {
        Self::new(TenantScope::default(), project_id)
    }

    pub fn tenant_scope(&self) -> &TenantScope {
        &self.tenant_scope
    }

    pub fn platform_id(&self) -> &PlatformId {
        self.tenant_scope.platform_id()
    }

    pub fn company_id(&self) -> &CompanyId {
        self.tenant_scope.company_id()
    }

    pub fn user_id(&self) -> &UserId {
        self.tenant_scope.user_id()
    }

    pub fn project_id(&self) -> &ProjectId {
        &self.project_id
    }
}

fn deserialize_non_empty_project_id<'de, D>(deserializer: D) -> Result<ProjectId, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let project_id = ProjectId::deserialize(deserializer)?;
    if project_id.as_ref().trim().is_empty() {
        return Err(serde::de::Error::custom(IdValidationError::new("project id")));
    }
    Ok(project_id)
}

string_id!(MessageId);
string_id!(ModelId);
string_id!(ProjectId);
string_id!(ProviderId);
string_id!(QuestionId);
string_id!(RequestId);
string_id!(SessionId);
string_id!(TaskId);
string_id!(TodoId);
string_id!(ToolId);
string_id!(WorktreeId);
