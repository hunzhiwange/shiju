use anyhow::{Context, Result};
use std::collections::HashMap;
use std::path::Path;

use super::channels::{
    decrypt_channel_secrets_isolated, decrypt_optional_secret, encrypt_channel_secrets,
    encrypt_optional_secret,
};
use super::config::Config;

pub fn decrypt_vec_secrets(
    store: &secret_store::secrets::SecretStore,
    values: &mut [String],
    field_name: &str,
) -> Result<()> {
    for (idx, value) in values.iter_mut().enumerate() {
        if secret_store::secrets::SecretStore::is_encrypted(value) {
            *value = store
                .decrypt(value)
                .with_context(|| format!("Failed to decrypt {field_name}[{idx}]"))?;
        }
    }
    Ok(())
}

pub fn decrypt_map_secrets(
    store: &secret_store::secrets::SecretStore,
    values: &mut HashMap<String, String>,
    field_name: &str,
) -> Result<()> {
    for (key, value) in values.iter_mut() {
        if secret_store::secrets::SecretStore::is_encrypted(value) {
            *value = store
                .decrypt(value)
                .with_context(|| format!("Failed to decrypt {field_name}.{key}"))?;
        }
    }
    Ok(())
}

pub fn encrypt_vec_secrets(
    store: &secret_store::secrets::SecretStore,
    values: &mut [String],
    field_name: &str,
) -> Result<()> {
    for (idx, value) in values.iter_mut().enumerate() {
        if !secret_store::secrets::SecretStore::is_encrypted(value) {
            *value = store
                .encrypt(value)
                .with_context(|| format!("Failed to encrypt {field_name}[{idx}]"))?;
        }
    }
    Ok(())
}

pub fn encrypt_map_secrets(
    store: &secret_store::secrets::SecretStore,
    values: &mut HashMap<String, String>,
    field_name: &str,
) -> Result<()> {
    for (key, value) in values.iter_mut() {
        if !secret_store::secrets::SecretStore::is_encrypted(value) {
            *value = store
                .encrypt(value)
                .with_context(|| format!("Failed to encrypt {field_name}.{key}"))?;
        }
    }
    Ok(())
}

pub fn decrypt_config_secrets(config: &mut Config, vibewindow_dir: &Path) -> Result<()> {
    let store =
        secret_store::secrets::SecretStore::new(vibewindow_dir, config.secrets.encrypt);
    decrypt_optional_secret(&store, &mut config.api_key, "config.api_key")?;
    decrypt_optional_secret(&store, &mut config.proxy.http_proxy, "config.proxy.http_proxy")?;
    decrypt_optional_secret(&store, &mut config.proxy.https_proxy, "config.proxy.https_proxy")?;
    decrypt_optional_secret(&store, &mut config.proxy.all_proxy, "config.proxy.all_proxy")?;
    decrypt_optional_secret(
        &store,
        &mut config.browser.computer_use.api_key,
        "config.browser.computer_use.api_key",
    )?;
    decrypt_optional_secret(
        &store,
        &mut config.web_search.brave_api_key,
        "config.web_search.brave_api_key",
    )?;
    if decrypt_optional_secret(
        &store,
        &mut config.storage.provider.config.db_url,
        "config.storage.provider.config.db_url",
    )
    .is_err()
    {
        tracing::warn!("Could not decrypt the memory database URL. Replace it in memory storage settings.");
    }
    decrypt_vec_secrets(&store, &mut config.gateway.paired_tokens, "config.gateway.paired_tokens")?;
    for route in &mut config.embedding_routes {
        decrypt_optional_secret(&store, &mut route.api_key, "config.embedding_routes.*.api_key")?;
    }
    decrypt_channel_secrets_isolated(&store, &mut config.channels_config)?;
    Ok(())
}

pub fn encrypt_config_secrets(config_to_save: &mut Config) -> Result<()> {
    let vibewindow_dir =
        config_to_save.config_path.parent().context("Config path must have a parent directory")?;
    let store = secret_store::secrets::SecretStore::new(
        vibewindow_dir,
        config_to_save.secrets.encrypt,
    );

    encrypt_optional_secret(&store, &mut config_to_save.api_key, "config.api_key")?;
    encrypt_optional_secret(
        &store,
        &mut config_to_save.proxy.http_proxy,
        "config.proxy.http_proxy",
    )?;
    encrypt_optional_secret(
        &store,
        &mut config_to_save.proxy.https_proxy,
        "config.proxy.https_proxy",
    )?;
    encrypt_optional_secret(&store, &mut config_to_save.proxy.all_proxy, "config.proxy.all_proxy")?;

    encrypt_optional_secret(
        &store,
        &mut config_to_save.browser.computer_use.api_key,
        "config.browser.computer_use.api_key",
    )?;

    encrypt_optional_secret(
        &store,
        &mut config_to_save.web_search.brave_api_key,
        "config.web_search.brave_api_key",
    )?;

    encrypt_optional_secret(
        &store,
        &mut config_to_save.storage.provider.config.db_url,
        "config.storage.provider.config.db_url",
    )?;
    encrypt_vec_secrets(
        &store,
        &mut config_to_save.gateway.paired_tokens,
        "config.gateway.paired_tokens",
    )?;

    for route in &mut config_to_save.embedding_routes {
        encrypt_optional_secret(&store, &mut route.api_key, "config.embedding_routes.*.api_key")?;
    }

    encrypt_channel_secrets(&store, &mut config_to_save.channels_config)?;

    Ok(())
}
