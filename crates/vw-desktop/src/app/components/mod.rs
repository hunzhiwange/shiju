pub mod about_modal;
pub(crate) mod agent_apps_diagnostics;
#[path = "agent_apps/aggregation_pi.rs"]
pub(crate) mod aggregation_pi;

pub mod animated_text;

pub mod status_animation;

#[cfg(not(target_arch = "wasm32"))]
pub mod startup_transition;

pub mod task_pet;

pub mod chat_panel;

pub mod code_review;
#[cfg(test)]
#[path = "code_review_tests.rs"]
mod code_review_tests;

pub mod color_picker;

pub mod number_input;

pub mod svg_path;

pub mod editor;

pub mod file_tree;

pub mod git_panel;

pub(crate) mod sidebar_divider;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod workbench_sidebar;

pub mod input_mention_highlighter;

pub mod input_panel;

pub(crate) mod cli_command_help;
pub mod install_cli_modal;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod install_web_modal;

pub mod markdown_editor;

pub mod model_hover_tooltip;

pub mod notification;


pub mod toast;
#[cfg(test)]
#[path = "toast_tests.rs"]
mod toast_tests;

pub mod text_editor_context_menu;

pub mod text_editor_scroll_panel;

pub mod overlays;

pub mod preview_panel;

pub mod search_panel;

#[cfg(test)]
#[path = "search_panel_tests.rs"]
mod search_panel_tests;

pub mod system_settings;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod system_settings_computer_control;
pub(crate) mod system_settings_archived_chats;
pub mod system_settings_search;
#[cfg(test)]
#[path = "system_settings_search_tests.rs"]
mod system_settings_search_tests;

pub mod system_settings_agents;

pub mod system_settings_autonomy;

pub mod system_settings_acp;

pub mod system_settings_mcp;

pub mod system_settings_common;

pub mod system_settings_help;

pub mod system_settings_channels;

pub mod system_settings_cron;

pub mod system_settings_dialogue_flow;

pub mod system_settings_quick_messages;

pub mod system_settings_editor;

pub mod system_settings_embedding_routes;

pub mod system_settings_general;

pub mod system_settings_gateway;

pub mod system_settings_gateway_client;

pub mod system_settings_hooks;

pub mod system_settings_models;

pub mod system_settings_model_routes;

pub mod system_settings_query_classification;

pub mod system_settings_observability;

pub mod system_settings_storage;

pub mod system_settings_projects;

pub mod system_settings_providers;

pub mod system_settings_proxy;

pub mod system_settings_tunnel;

pub mod system_settings_memory;

pub mod system_settings_reliability;

pub mod system_settings_multimodal;

pub mod system_settings_network;

pub mod system_settings_web_search;

pub mod system_settings_scheduler;

pub mod system_settings_browser;

pub mod system_settings_http_request;

pub mod system_settings_security;

pub mod system_settings_skills;

pub mod system_settings_themes;

pub mod tab_bar;

pub mod terminal_panel;


pub mod top_bar;

pub(crate) mod account_status;
pub mod widgets;

#[cfg(not(target_arch = "wasm32"))]
pub mod mcp_app_panel;

pub(crate) mod system_settings_apps;
pub(crate) mod third_party_resources;
pub(crate) mod third_party_settings;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod system_settings_auth;

#[path = "agent_apps/aggregation_omp.rs"]
pub(crate) mod aggregation_omp;
pub(crate) mod app_providers;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod apps_usage_cards;
#[cfg(not(target_arch = "wasm32"))]
#[cfg(all(test, not(target_arch = "wasm32")))]
mod apps_usage_details_tests;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod apps_usage_settings;

pub mod system_settings_companion;

#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod voice_chat;

#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod system_settings_voice;

#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod voice_recordings;

#[path = "agent_apps/aggregation_omo.rs"]
pub(crate) mod aggregation_omo;

#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod voice_onboarding;



#[cfg(test)]
#[path = "editor_settings_fields_tests.rs"]
mod editor_settings_fields_tests;

mod editor_settings_fields;

#[path = "agent_apps/hermes_dashboard.rs"]
pub(crate) mod hermes_dashboard;

#[path = "agent_apps/hermes_memory.rs"]
pub(crate) mod hermes_memory;

#[path = "agent_apps/openclaw_model.rs"]
pub(crate) mod openclaw_model;

#[path = "agent_apps/openclaw_catalog.rs"]
pub(crate) mod openclaw_catalog;


#[path = "agent_apps/openclaw_defaults.rs"]
pub(crate) mod openclaw_defaults;

#[path = "agent_apps/openclaw_tools.rs"]
pub(crate) mod openclaw_tools;

#[path = "agent_apps/openclaw_env.rs"]
pub(crate) mod openclaw_env;

#[path = "agent_apps/hermes_memory_limits.rs"]
pub(crate) mod hermes_memory_limits;

#[path = "agent_apps/daily_memory.rs"]
pub(crate) mod daily_memory;


#[path = "agent_apps/workspace_files.rs"]
pub(crate) mod workspace_files;


#[path = "project_profiles/selection.rs"]
pub(crate) mod project_profile_selection;

#[path = "agent_apps/external_sessions.rs"]
pub(crate) mod external_sessions;




#[cfg(all(test, not(target_arch="wasm32")))]
#[path="install_cli_modal_tests.rs"]
mod install_cli_modal_tests;
