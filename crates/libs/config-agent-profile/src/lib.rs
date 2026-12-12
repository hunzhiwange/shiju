use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum AgentRuntime {
    #[default]
    Native,
    Acp {
        backend: String,
    },
}

impl<'de> Deserialize<'de> for AgentRuntime {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
        enum RuntimeShape {
            Native {},
            Acp {
                #[serde(deserialize_with = "nonempty_string")]
                backend: String,
            },
        }
        Ok(match RuntimeShape::deserialize(deserializer)? {
            RuntimeShape::Native {} => Self::Native,
            RuntimeShape::Acp { backend } => Self::Acp { backend },
        })
    }
}

fn nonempty_string<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<String, D::Error> {
    let value = String::deserialize(deserializer)?;
    if value.trim().is_empty() {
        return Err(serde::de::Error::custom("reference must not be empty"));
    }
    Ok(value)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AgentModelReference {
    #[serde(deserialize_with = "nonempty_string")]
    pub provider: String,
    #[serde(deserialize_with = "nonempty_string")]
    pub model: String,
}

#[derive(Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "mode", content = "value", rename_all = "snake_case", deny_unknown_fields)]
pub enum AgentDefault<T> {
    #[default]
    Inherit,
    Fixed(T),
}

impl<T> std::fmt::Debug for AgentDefault<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Inherit => "Inherit",
            Self::Fixed(_) => "Fixed([REDACTED])",
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct AgentDefaults {
    pub model: AgentDefault<AgentModelReference>,
    pub permission: AgentDefault<Value>,
    pub full_access: bool,
    pub skills: AgentDefault<Vec<String>>,
    pub mcp: AgentDefault<Vec<String>>,
}

impl AgentDefaults {
    pub fn restrict_for_employee(&mut self) {
        self.skills = AgentDefault::Fixed(Vec::new());
        self.mcp = AgentDefault::Fixed(Vec::new());
        self.full_access = false;
    }
}

#[cfg(test)]
mod agent_profile_tests;
