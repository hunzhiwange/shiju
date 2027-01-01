pub mod views {
    pub mod modals {
        pub mod create_project;
        pub mod custom_section;
        pub mod file_tree_delete;
        pub mod recent_project_remove;
        pub mod rename;
    }
    pub mod project {
        pub mod handles;
        pub mod layout;
        pub mod row_styles;
        pub mod utils;
        pub mod badge_styles;
        pub mod composition;
        pub mod components {
            pub mod custom_sections;
            pub mod session_actions;
            pub mod session_row;
            pub mod sessions_panel;
            pub mod task_status_group;
            pub mod new_session;
            pub mod projects_list;
        }
    }
}
pub mod file_tree;
pub mod basic;
pub mod interaction;
pub mod operations;
pub mod file_manager;

pub mod project_message;

pub mod projects;
pub mod project_order;

pub mod workspace_state;

pub mod project_edit_view;

#[cfg(test)]
mod desktop_split_02_tests;

#[cfg(test)]
mod desktop_split_03_tests;

#[cfg(test)]
mod desktop_split_26_tests;

#[cfg(test)]
mod desktop_split_19_tests;

#[cfg(test)]
mod host_module_7_tests;

#[cfg(test)]
mod host_module_8_tests;

#[cfg(test)]
mod host_module_9_tests;

#[cfg(test)]
mod host_module_38_tests;

pub mod project_state;

#[cfg(test)]
mod host_module_31_tests;

#[cfg(test)]
mod host_module_41_tests;
