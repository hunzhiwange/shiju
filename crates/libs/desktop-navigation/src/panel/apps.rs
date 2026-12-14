use crate::{components::top_bar::types::AppTab, ui_types::Screen};
pub enum Message {
    OpenKnowledge,
    OpenWorkflowTool,
    OpenThirdPartyAgents,
    AppsOpenMostRecent,
    AppsSearchChanged(String),
}
pub enum Effect {
    OpenKnowledge,
    OpenWorkflowTool,
    OpenThirdPartyAgents,
    OpenRecent(String),
}
pub struct Context<'a> {
    pub open_tabs: &'a mut Vec<AppTab>,
    pub active_tab_id: &'a mut Option<String>,
    pub screen: &'a mut Screen,
    pub apps_search_query: &'a mut String,
}
pub fn update(
    app: Context<'_>,
    workflow_tab_id: &str,
    recent_project: Option<&str>,
    message: Message,
) -> Option<Effect> {
    match message {
        Message::OpenKnowledge => {
            let id = "knowledge".to_string();
            if !(*app.open_tabs).iter().any(|t| t.id == id) {
                (*app.open_tabs).push(AppTab {
                    id: id.clone(),
                    title: "知识库".to_string(),
                    screen: Screen::Knowledge,
                    project_path: None,
                });
            }
            (*app.active_tab_id) = Some(id);
            (*app.screen) = Screen::Knowledge;
            Some(Effect::OpenKnowledge)
        }
        Message::OpenWorkflowTool => {
            let id = workflow_tab_id.to_string();
            if !(*app.open_tabs).iter().any(|t| t.id == id) {
                (*app.open_tabs).push(AppTab {
                    id: id.clone(),
                    title: "工作流".to_string(),
                    screen: Screen::WorkflowTool,
                    project_path: None,
                });
            }
            (*app.active_tab_id) = Some(id);
            (*app.screen) = Screen::WorkflowTool;
            Some(Effect::OpenWorkflowTool)
        }
        Message::OpenThirdPartyAgents => {
            let id = "third_party_agents".to_string();
            if !app.open_tabs.iter().any(|tab| tab.id == id) {
                app.open_tabs.push(AppTab { id: id.clone(), title: "第三方智能体".into(),
                    screen: Screen::ThirdPartyAgents, project_path: None });
            }
            *app.active_tab_id = Some(id);
            *app.screen = Screen::ThirdPartyAgents;
            Some(Effect::OpenThirdPartyAgents)
        }
        Message::AppsOpenMostRecent => {
            if let Some(path) = recent_project.map(str::to_owned) {
                return Some(Effect::OpenRecent(path));
            }
            None
        }
        Message::AppsSearchChanged(v) => {
            (*app.apps_search_query) = v;
            None
        }
    }
}

#[cfg(test)]
#[path = "apps_tests.rs"]
mod tests;
