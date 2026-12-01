//! Provider 认证、plugin hooks 与 Gateway 实例控制命令。

use std::io::{Read, Write};

use anyhow::{Result, bail};
use clap::Subcommand;
use serde_json::{Value, json};

use cli_api_core::context::ApiContext;
use cli_api_core::input::read_json_input;
use cli_api_core::output;

/// Provider 查询与 OAuth 操作。
#[derive(Subcommand, Debug)]
pub enum ProviderCommands {
    /// 列出 Gateway 可见的 provider。
    List,
    /// 列出 provider 支持的认证方式。
    Auth,
    /// 列出稳定方法 ID 和可用方式。
    ConnectionMethods,
    /// 列出当前用户的模型连接。
    Connections,
    /// 按稳定方法 ID 建立模型连接。
    Connect {
        #[arg(value_parser = parse_required_value)]
        provider_id: String,
        #[arg(long, value_parser = parse_required_value)]
        method: String,
        /// 方法专属 JSON，来源为文件、`-` stdin 或 `env:NAME`。
        #[arg(long, value_parser = parse_required_value)]
        input: Option<String>,
    },
    /// 为当前目录选用连接。
    Select {
        #[arg(value_parser = parse_required_value)]
        connection_id: String,
    },
    /// 断开模型连接。
    Disconnect {
        #[arg(value_parser = parse_required_value)]
        connection_id: String,
    },
    /// 查看或取消授权流程。
    ConnectionFlow {
        #[command(subcommand)]
        command: ProviderConnectionFlowCommands,
    },
    /// 执行 provider OAuth 流程。
    Oauth {
        /// OAuth 操作。
        #[command(subcommand)]
        command: ProviderOauthCommands,
    },
}

#[derive(Subcommand, Debug)]
pub enum ProviderConnectionFlowCommands {
    /// 查询授权进度。
    Status {
        #[arg(value_parser = parse_required_value)]
        method_id: String,
        #[arg(value_parser = parse_required_value)]
        flow_id: String,
    },
    /// 取消授权。
    Cancel {
        #[arg(value_parser = parse_required_value)]
        method_id: String,
        #[arg(value_parser = parse_required_value)]
        flow_id: String,
    },
}

/// Provider OAuth 操作。
#[derive(Subcommand, Debug)]
pub enum ProviderOauthCommands {
    /// 启动 OAuth 授权。
    Authorize {
        /// Provider 稳定标识。
        #[arg(value_parser = parse_required_value)]
        provider_id: String,
        /// Provider 认证方式索引。
        #[arg(long)]
        method: usize,
    },
    /// 提交 OAuth 回调 code。
    Callback {
        /// Provider 稳定标识。
        #[arg(value_parser = parse_required_value)]
        provider_id: String,
        /// Provider 认证方式索引。
        #[arg(long)]
        method: usize,
        /// JSON 来源：文件、`-` stdin 或 `env:NAME`；格式为 `{"code":"..."}`。
        #[arg(long, value_parser = parse_required_value)]
        input: String,
    },
}

/// 认证、hooks 与实例控制操作。
#[derive(Subcommand, Debug)]
pub enum ControlCommands {
    /// 管理 provider 认证材料。
    Auth {
        /// 认证材料操作。
        #[command(subcommand)]
        command: AuthCommands,
    },
    /// 管理 plugin hook 信任与审计。
    Hooks {
        /// Hook 操作。
        #[command(subcommand)]
        command: HookCommands,
    },
    /// 执行租户全局实例操作。
    Global {
        /// 全局实例操作。
        #[command(subcommand)]
        command: GlobalControlCommands,
    },
    /// 执行目录实例操作。
    Instance {
        /// 目录实例操作。
        #[command(subcommand)]
        command: InstanceControlCommands,
    },
}

/// Provider 认证材料操作。
#[derive(Subcommand, Debug)]
pub enum AuthCommands {
    /// 从安全输入来源保存认证材料。
    Set {
        /// Provider 稳定标识。
        #[arg(value_parser = parse_required_value)]
        provider_id: String,
        /// JSON 来源：文件、`-` stdin 或 `env:NAME`；不得直接传认证材料。
        #[arg(long, value_parser = parse_required_value)]
        input: String,
    },
    /// 删除 provider 认证材料。
    Remove {
        /// Provider 稳定标识。
        #[arg(value_parser = parse_required_value)]
        provider_id: String,
    },
}

/// Plugin hook 操作。
#[derive(Subcommand, Debug)]
pub enum HookCommands {
    /// 列出已发现的 hooks。
    List,
    /// 信任当前 hook hash。
    Trust {
        /// Plugin 稳定标识。
        #[arg(long, value_parser = parse_required_value)]
        plugin_id: String,
        /// 当前 hook 内容 hash。
        #[arg(long, value_parser = parse_required_value)]
        hook_hash: String,
    },
    /// 撤销当前 hook hash 的信任。
    Revoke {
        /// Plugin 稳定标识。
        #[arg(long, value_parser = parse_required_value)]
        plugin_id: String,
        /// 当前 hook 内容 hash。
        #[arg(long, value_parser = parse_required_value)]
        hook_hash: String,
    },
    /// 读取安全字段组成的 hook 命令审计。
    Audit,
}

/// 全局实例操作。
#[derive(Subcommand, Debug)]
pub enum GlobalControlCommands {
    /// 释放当前租户的全部实例。
    Dispose,
}

/// 目录实例操作。
#[derive(Subcommand, Debug)]
pub enum InstanceControlCommands {
    /// 释放当前目录对应的实例。
    Dispose,
}

impl ControlCommands {
    pub fn dangerous_operation(
        &self,
        directory: Option<&str>,
        platform: &str,
        company: &str,
    ) -> Option<String> {
        let tenant = format!("{platform}/{company}");
        match self {
            Self::Auth { command: AuthCommands::Remove { provider_id } } => {
                Some(format!("remove auth for provider '{provider_id}' in tenant {tenant}"))
            }
            Self::Hooks { command: HookCommands::Trust { plugin_id, hook_hash } } => Some(format!(
                "trust hook '{hook_hash}' for plugin '{plugin_id}' in tenant {tenant}"
            )),
            Self::Hooks { command: HookCommands::Revoke { plugin_id, hook_hash } } => Some(
                format!("revoke hook '{hook_hash}' for plugin '{plugin_id}' in tenant {tenant}"),
            ),
            Self::Global { command: GlobalControlCommands::Dispose } => {
                Some(format!("dispose all instances for tenant {tenant}"))
            }
            Self::Instance { command: InstanceControlCommands::Dispose } => Some(format!(
                "dispose instance for directory '{}' in tenant {tenant}",
                directory.unwrap_or("<gateway-default>")
            )),
            Self::Auth { command: AuthCommands::Set { .. } }
            | Self::Hooks { command: HookCommands::List | HookCommands::Audit } => None,
        }
    }
}

pub async fn run_provider<R: Read, W: Write>(
    command: ProviderCommands,
    context: &ApiContext,
    stdin: &mut R,
    writer: &mut W,
) -> Result<()> {
    let client = gateway_model_provider::GatewayModelProviderClient::new(
        context.client().transport().clone(),
    );
    let directory = context.directory();
    let response = match command {
        ProviderCommands::List => json!(
            client
                .provider_list(directory)
                .await
                .map_err(anyhow::Error::msg)?
        ),
        ProviderCommands::Auth => json!(
            client
                .provider_auth_methods_for(directory)
                .await
                .map_err(anyhow::Error::msg)?
        ),
        ProviderCommands::ConnectionMethods => {
            json!(
                client
                    .provider_connection_methods(directory)
                    .await
                    .map_err(anyhow::Error::msg)?
            )
        }
        ProviderCommands::Connections => {
            json!(
                client
                    .provider_connections(directory)
                    .await
                    .map_err(anyhow::Error::msg)?
            )
        }
        ProviderCommands::Connect {
            provider_id,
            method,
            input,
        } => {
            let input = input
                .map(|source| read_json_input(&source, stdin))
                .transpose()?
                .unwrap_or_default();
            let request = gateway_model_provider::ProviderConnectRequest {
                provider_id,
                method_id: method,
                input,
            };
            json!(
                client
                    .connect_provider(directory, &request)
                    .await
                    .map_err(anyhow::Error::msg)?
            )
        }
        ProviderCommands::Select { connection_id } => {
            json!(
                client
                    .select_provider_connection(directory, &connection_id)
                    .await
                    .map_err(anyhow::Error::msg)?
            )
        }
        ProviderCommands::Disconnect { connection_id } => {
            json!(
                client
                    .disconnect_provider(directory, &connection_id)
                    .await
                    .map_err(anyhow::Error::msg)?
            )
        }
        ProviderCommands::ConnectionFlow {
            command: ProviderConnectionFlowCommands::Status { method_id, flow_id },
        } => {
            json!(
                client
                    .provider_connection_flow(directory, &method_id, &flow_id)
                    .await
                    .map_err(anyhow::Error::msg)?
            )
        }
        ProviderCommands::ConnectionFlow {
            command: ProviderConnectionFlowCommands::Cancel { method_id, flow_id },
        } => {
            json!(
                client
                    .cancel_provider_connection_flow(directory, &method_id, &flow_id)
                    .await
                    .map_err(anyhow::Error::msg)?
            )
        }
        ProviderCommands::Oauth {
            command:
                ProviderOauthCommands::Authorize {
                    provider_id,
                    method,
                },
        } => {
            json!(
                client
                    .provider_oauth_authorize(&provider_id, method)
                    .await
                    .map_err(anyhow::Error::msg)?
            )
        }
        ProviderCommands::Oauth {
            command:
                ProviderOauthCommands::Callback {
                    provider_id,
                    method,
                    input,
                },
        } => {
            let input = read_json_input(&input, stdin)?;
            let code = required_json_string(&input, "code")?;
            json!(
                client
                    .provider_oauth_callback(&provider_id, method, code)
                    .await
                    .map_err(anyhow::Error::msg)?
            )
        }
    };
    output::write_json(writer, &response, context.output_format())
}

pub async fn run<R: Read, W: Write>(
    command: ControlCommands,
    context: &ApiContext,
    stdin: &mut R,
    writer: &mut W,
) -> Result<()> {
    let client = context.client();
    let response = match command {
        ControlCommands::Auth { command: AuthCommands::Set { provider_id, input } } => {
            let info = read_json_input(&input, stdin)?;
            json!(gateway_model_provider::GatewayModelProviderClient::new(client.transport().clone()).set_provider_auth(context.directory(), &provider_id, &info).await.map_err(anyhow::Error::msg)?)
        }
        ControlCommands::Auth { command: AuthCommands::Remove { provider_id } } => {
            json!(gateway_model_provider::GatewayModelProviderClient::new(client.transport().clone()).remove_provider_auth(context.directory(), &provider_id).await.map_err(anyhow::Error::msg)?)
        }
        ControlCommands::Hooks { command: HookCommands::List } => {
            json!(client.hooks_get().await.map_err(anyhow::Error::msg)?)
        }
        ControlCommands::Hooks { command: HookCommands::Trust { plugin_id, hook_hash } } => {
            json!(client.hook_trust(&plugin_id, &hook_hash).await.map_err(anyhow::Error::msg)?)
        }
        ControlCommands::Hooks { command: HookCommands::Revoke { plugin_id, hook_hash } } => {
            json!(client.hook_revoke(&plugin_id, &hook_hash).await.map_err(anyhow::Error::msg)?)
        }
        ControlCommands::Hooks { command: HookCommands::Audit } => {
            json!(client.hook_audit_get().await.map_err(anyhow::Error::msg)?)
        }
        ControlCommands::Global { command: GlobalControlCommands::Dispose } => {
            let disposed = gateway_interaction::GatewayInteractionClient::new(client.transport().clone()).global_dispose().await.map_err(anyhow::Error::msg)?;
            dispose_response(context, "global", disposed)
        }
        ControlCommands::Instance { command: InstanceControlCommands::Dispose } => {
            let disposed =
                gateway_interaction::GatewayInteractionClient::new(client.transport().clone()).instance_dispose(context.directory()).await.map_err(anyhow::Error::msg)?;
            dispose_response(context, "instance", disposed)
        }
    };

    output::write_json(writer, &response, context.output_format())
}

fn dispose_response(context: &ApiContext, scope: &str, disposed: bool) -> Value {
    let tenant = context.client().endpoint().tenant_scope();
    let directory = if scope == "instance" { context.directory() } else { None };
    json!({
        "disposed": disposed,
        "target": {
            "scope": scope,
            "platform": tenant.platform_id().as_ref(),
            "company": tenant.company_id().as_ref(),
            "directory": directory,
        }
    })
}

fn required_json_string<'a>(value: &'a Value, field: &str) -> Result<&'a str> {
    let Some(value) = value.get(field).and_then(Value::as_str).map(str::trim) else {
        bail!("OAuth callback {field} must be a string");
    };
    if value.is_empty() {
        bail!("OAuth callback {field} must not be empty");
    }
    Ok(value)
}

fn parse_required_value(value: &str) -> Result<String, String> {
    if value.trim().is_empty() {
        return Err("value must not be empty".to_string());
    }
    Ok(value.to_string())
}
