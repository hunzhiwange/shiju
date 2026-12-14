use secret_store::secrets::SecretStore;
use anyhow::{Context, Result};

pub(crate) fn is_valid_env_var_name(name: &str) -> bool {
    let mut chars = name.chars();
    match chars.next() {
        Some(first) if first.is_ascii_alphabetic() || first == '_' => {}
        _ => return false,
    }
    chars.all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
}

pub fn decrypt_optional_secret(
    store: &SecretStore,
    value: &mut Option<String>,
    field_name: &str,
) -> Result<()> {
    if let Some(raw) = value.clone() {
        if SecretStore::is_encrypted(&raw) {
            *value = Some(
                store.decrypt(&raw).with_context(|| format!("Failed to decrypt {field_name}"))?,
            );
        }
    }
    Ok(())
}

pub fn decrypt_secret(
    store: &SecretStore,
    value: &mut String,
    field_name: &str,
) -> Result<()> {
    if SecretStore::is_encrypted(value) {
        *value = store.decrypt(value).with_context(|| format!("Failed to decrypt {field_name}"))?;
    }
    Ok(())
}

pub fn encrypt_optional_secret(
    store: &SecretStore,
    value: &mut Option<String>,
    field_name: &str,
) -> Result<()> {
    if let Some(raw) = value.clone() {
        if !SecretStore::is_encrypted(&raw) {
            *value = Some(
                store.encrypt(&raw).with_context(|| format!("Failed to encrypt {field_name}"))?,
            );
        }
    }
    Ok(())
}

pub fn encrypt_secret(
    store: &SecretStore,
    value: &mut String,
    field_name: &str,
) -> Result<()> {
    if !SecretStore::is_encrypted(value) {
        *value = store.encrypt(value).with_context(|| format!("Failed to encrypt {field_name}"))?;
    }
    Ok(())
}
