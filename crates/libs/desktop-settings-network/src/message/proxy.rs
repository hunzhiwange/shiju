use crate::Message as SettingsMessage;
use crate::app_init::state::ProxySettingsState;
use super::parse_comma_or_newline_list;






fn persist_proxy_settings(app: &mut ProxySettingsState) -> Effect {
    let s = &app;
    let enabled = s.enabled;
    let scope = s.scope;
    let http_proxy = s.http_proxy.trim().to_string();
    let https_proxy = s.https_proxy.trim().to_string();
    let all_proxy = s.all_proxy.trim().to_string();
    let no_proxy = parse_comma_or_newline_list(&s.no_proxy_input);
    let services = parse_comma_or_newline_list(&s.services_input);

    {
        let proxy = config_proxy::ProxyConfig {
            enabled,
            scope,
            http_proxy: if http_proxy.is_empty() { None } else { Some(http_proxy) },
            https_proxy: if https_proxy.is_empty() { None } else { Some(https_proxy) },
            all_proxy: if all_proxy.is_empty() { None } else { Some(all_proxy) },
            no_proxy,
            services,
        };

        Effect::Persist(proxy)
    }
}

pub fn update(app: &mut ProxySettingsState, message: SettingsMessage) -> Effect {
    match message {
        SettingsMessage::ProxyEnabledToggled(v) => {
            app.enabled = v;
            app.save_error = None;
            persist_proxy_settings(app)
        }
        SettingsMessage::ProxyScopeTextChanged(v) => {
            app.scope = match v.trim().to_ascii_lowercase().as_str() {
                "environment" | "env" | "系统环境" => {
                    config_proxy::ProxyScope::Environment
                }
                "services" | "service" | "指定服务" => {
                    config_proxy::ProxyScope::Services
                }
                _ => config_proxy::ProxyScope::Vibewindow,
            };
            app.save_error = None;
            persist_proxy_settings(app)
        }
        SettingsMessage::ProxyHttpChanged(v) => {
            app.http_proxy = v;
            app.save_error = None;
            persist_proxy_settings(app)
        }
        SettingsMessage::ProxyHttpsChanged(v) => {
            app.https_proxy = v;
            app.save_error = None;
            persist_proxy_settings(app)
        }
        SettingsMessage::ProxyAllChanged(v) => {
            app.all_proxy = v;
            app.save_error = None;
            persist_proxy_settings(app)
        }
        SettingsMessage::ProxyNoProxyChanged(v) => {
            app.no_proxy_input = v;
            app.save_error = None;
            persist_proxy_settings(app)
        }
        SettingsMessage::ProxyServicesChanged(v) => {
            app.services_input = v;
            app.save_error = None;
            persist_proxy_settings(app)
        }
        SettingsMessage::ProxyNoProxyEdited(edit) => {
            if !edit.apply(&mut app.no_proxy_input, &mut app.no_proxy_draft) {
                return Effect::None;
            }
            app.save_error = None;
            persist_proxy_settings(app)
        }
        SettingsMessage::ProxyServicesEdited(edit) => {
            if !edit.apply(&mut app.services_input, &mut app.services_draft) {
                return Effect::None;
            }
            app.save_error = None;
            persist_proxy_settings(app)
        }
        SettingsMessage::ProxyHelpOpen => {
            app.show_help_modal = true;
            Effect::None
        }
        SettingsMessage::ProxyHelpClose => {
            app.show_help_modal = false;
            Effect::None
        }
        _ => Effect::None,
    }
}
#[cfg(test)]
#[path = "proxy_tests.rs"]
mod proxy_tests;

pub enum Effect { None, Persist(config_proxy::ProxyConfig) }

pub fn apply_config(target: &mut config_proxy::ProxyConfig, value: config_proxy::ProxyConfig) {
        target.enabled = value.enabled;
        target.scope = value.scope;
        target.http_proxy = value.http_proxy;
        target.https_proxy = value.https_proxy;
        target.all_proxy = value.all_proxy;
        target.no_proxy = value.no_proxy;
        target.services = value.services;
}
