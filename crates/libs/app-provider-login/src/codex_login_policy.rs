use std::collections::{BTreeMap, BTreeSet};

use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use app_auth_codex::identity::extract_codex_auth_user_identity;

use super::codex_login_material::{
    codex_auth_has_credential_login_material, codex_auth_has_login_material,
    codex_auth_has_openai_account_material, codex_live_auth_is_stale_third_party_residue,
    extract_codex_auth_api_key,
};

pub const STASH_FILENAME: &str = "shiju-login-stash.json";

const STASH_VERSION: u32 = 1;

#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct LoginStash {
    #[serde(default)]
    pub logins: BTreeMap<String, Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last: Option<String>,
    #[serde(default)]
    pub version: u32,
    #[serde(skip)]
    pub initialized: bool,
}

impl LoginStash {
    pub fn seeded_from_rows<'a>(row_auths: impl IntoIterator<Item = &'a Value>) -> Self {
        let mut stash = Self { version: STASH_VERSION, ..Self::default() };
        for auth in row_auths {
            if let Some(id) = oauth_identity(auth) {
                stash.logins.entry(id).or_insert_with(|| auth.clone());
            }
        }
        stash
    }

    pub fn loaded<'a>(
        self,
        row_auths: impl IntoIterator<Item = &'a Value>,
        live: Option<&Value>,
    ) -> Self {
        if self.version >= STASH_VERSION {
            return Self { initialized: true, ..self };
        }
        self.upgraded(row_auths, live)
    }

    fn upgraded<'a>(
        self,
        row_auths: impl IntoIterator<Item = &'a Value>,
        live: Option<&Value>,
    ) -> Self {
        let last = self.last.as_ref().and_then(|id| self.logins.get(id)).map(identity);
        let mut logins: BTreeMap<String, Value> =
            self.logins.into_values().map(|auth| (identity(&auth), auth)).collect();
        let live = live.filter(|auth| codex_auth_has_credential_login_material(auth));
        let users: BTreeSet<String> =
            logins.values().chain(live).filter_map(extract_codex_auth_user_identity).collect();
        let live_id = live.map(identity);
        for auth in row_auths {
            let Some(id) = oauth_identity(auth) else {
                continue;
            };
            let same_user =
                extract_codex_auth_user_identity(auth).is_some_and(|user| users.contains(&user));
            if same_user && live_id.as_ref() != Some(&id) {
                logins.entry(id).or_insert_with(|| auth.clone());
            }
        }
        Self { logins, last, version: STASH_VERSION, initialized: false }
    }

    fn put(&mut self, auth: &Value) {
        let id = identity(auth);
        self.logins.insert(id.clone(), auth.clone());
        self.last = Some(id);
    }

    fn take(&mut self, id: &str) -> Option<Value> {
        let auth = self.logins.remove(id)?;
        if self.last.as_deref() == Some(id) {
            self.last = None;
        }
        Some(auth)
    }
}

fn identity(auth: &Value) -> String {
    let user = extract_codex_auth_user_identity(auth);
    let account = auth
        .pointer("/tokens/account_id")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|id| !id.is_empty());
    match (user, account) {
        (Some(user), Some(account)) => format!("{user}|account:{account}"),
        (Some(user), None) => user,
        (None, Some(account)) => format!("account:{account}"),
        (None, None) if extract_codex_auth_api_key(auth).is_some() => "api-key".to_string(),
        (None, None) => "unknown".to_string(),
    }
}

fn oauth_identity(auth: &Value) -> Option<String> {
    codex_auth_has_credential_login_material(auth).then(|| identity(auth))
}

fn is_api_key_credential(auth: &Value) -> bool {
    extract_codex_auth_api_key(auth).is_some() && !codex_auth_has_credential_login_material(auth)
}

fn is_residue(auth: &Value, third_party_keys: &[String]) -> bool {
    codex_live_auth_is_stale_third_party_residue(auth)
        && extract_codex_auth_api_key(auth).is_some_and(|key| third_party_keys.contains(&key))
}

#[derive(Clone, Copy)]
pub enum AuthTarget<'a> {
    ThirdParty { preserve: bool },
    Official { row_auth: &'a Value },
    Managed { auth: &'a Value },
}

pub struct AuthInput<'a> {
    pub live: Option<&'a Value>,
    pub live_is_managed: bool,
    pub third_party_keys: &'a [String],
    pub leaving_official: Option<&'a Value>,
    pub target: AuthTarget<'a>,
    pub stash: LoginStash,
}

#[derive(Clone, PartialEq)]
pub struct AuthPlan {
    pub auth: Option<Option<Value>>,
    pub stash: Option<LoginStash>,
    pub login_on_disk: bool,
}

pub fn plan(input: AuthInput<'_>) -> AuthPlan {
    let original = input.stash.clone();
    let mut stash = input.stash;
    let managed = input.live_is_managed;
    let residue =
        input.live.is_some_and(|auth| !managed && is_residue(auth, input.third_party_keys));
    let native =
        input.live.filter(|auth| !managed && !residue && codex_auth_has_login_material(auth));

    if let Some(row_auth) = input.leaving_official
        && native.is_none()
        && !managed
    {
        match oauth_identity(row_auth) {
            Some(id) => {
                stash.take(&id);
            }
            None => {
                if let Some(last) = stash.last.take() {
                    stash.logins.remove(&last);
                }
            }
        }
        stash.last = None;
    }

    let auth = match input.target {
        AuthTarget::ThirdParty { preserve } => {
            if let Some(live) = native.filter(|_| !preserve) {
                stash.put(live);
            }
            (managed || residue || (!preserve && input.live.is_some())).then_some(None)
        }
        AuthTarget::Managed { auth } => {
            if let Some(live) = native {
                stash.put(live);
            }
            Some(Some(auth.clone()))
        }
        AuthTarget::Official { row_auth } => {
            official(row_auth, native, managed || residue, &mut stash)
        }
    };

    let login_on_disk = match &auth {
        None => native.is_some_and(codex_auth_has_openai_account_material),
        Some(None) => false,
        Some(Some(auth)) => codex_auth_has_openai_account_material(auth),
    };
    let changed = stash != original || !original.initialized;
    AuthPlan {
        auth,
        stash: changed.then_some(LoginStash { initialized: true, ..stash }),
        login_on_disk,
    }
}

fn official(
    row_auth: &Value,
    native: Option<&Value>,
    clearable: bool,
    stash: &mut LoginStash,
) -> Option<Option<Value>> {
    if is_api_key_credential(row_auth) {
        if let Some(live) = native.filter(|live| *live != row_auth) {
            stash.put(live);
        }
        return Some(Some(row_auth.clone()));
    }

    let wanted = oauth_identity(row_auth);
    if let Some(live) = native {
        let id = wanted.filter(|id| identity(live) != *id)?;
        let saved = stash.take(&id)?;
        stash.put(live);
        return Some(Some(saved));
    }

    let restored = match wanted {
        Some(id) => stash.take(&id),
        None => stash.last.clone().and_then(|id| stash.take(&id)),
    };
    match restored {
        Some(saved) => Some(Some(saved)),
        None => clearable.then_some(None),
    }
}
