#[derive(Debug, Clone)]
pub enum Message {
 ShortcutSearchChanged(Option<String>),
 QuickMessageSelected(usize), QuickMessageGroupChanged(Option<config_ui::QuickMessageGroup>),
 EmployeeCommandMenuChanged(bool),
 EmployeeCommandSelected { input: &'static str, needs_argument: bool },
 #[cfg(not(target_arch = "wasm32"))]
 MediaShortcutMenuChanged(bool),
 #[cfg(not(target_arch = "wasm32"))]
 Knowledge(desktop_session::message::chat::selection::KnowledgeMessage),
 #[cfg(not(target_arch = "wasm32"))]
 SelectComputerControl,
 #[cfg(not(target_arch = "wasm32"))]
 SelectMemoCreate,
 #[cfg(not(target_arch = "wasm32"))]
 SelectStickyCreate,
 #[cfg(not(target_arch = "wasm32"))]
 CreateTaskPlan,
 #[cfg(not(target_arch = "wasm32"))]
 RunTaskPlan,
 #[cfg(not(target_arch = "wasm32"))]
 GitCommitChinese,
 #[cfg(not(target_arch = "wasm32"))]
 GitCommitEnglish,
 #[cfg(not(target_arch = "wasm32"))]
 WorkbenchTaskSchedulerPageChanged(Option<desktop_session::message::chat::input::popovers::WorkbenchTaskSchedulerPage>),
 #[cfg(not(target_arch = "wasm32"))]
 WorkbenchTaskNative(desktop_session::message::chat::input::popovers::WorkbenchNativeEvent),
 #[cfg(not(target_arch = "wasm32"))]
 WorkbenchTaskModelSelected(Option<String>),
 #[cfg(not(target_arch = "wasm32"))]
 WorkbenchTaskTuiSelected(String),
 #[cfg(not(target_arch = "wasm32"))]
 MediaPromptSelected(String),
 #[cfg(not(target_arch = "wasm32"))]
 OpenMediaModelPicker(vw_api_media::MediaOperation),
 #[cfg(not(target_arch = "wasm32"))]
 BackFromMediaModelPicker,
 #[cfg(not(target_arch = "wasm32"))]
 MediaModelPicked {
     operation: vw_api_media::MediaOperation,
     selection: Option<vw_api_media::MediaModelSelection>,
 },
 #[cfg(not(target_arch = "wasm32"))]
 SelectVideoEditorSkill,
 #[cfg(not(target_arch = "wasm32"))]
 SelectKnowledgeBaseSkill,
 #[cfg(not(target_arch = "wasm32"))]
 SelectAppDevelopmentSkill,
 #[cfg(not(target_arch = "wasm32"))]
 SelectAppManagementSkill,
 #[cfg(not(target_arch = "wasm32"))]
 SelectSkillDevelopmentSkill,
 #[cfg(not(target_arch = "wasm32"))]
 SelectSkillManagementSkill,
 #[cfg(not(target_arch = "wasm32"))]
 SelectShijuSkill(u64),
 #[cfg(not(target_arch = "wasm32"))]
 RefreshInstalledSkills,
 #[cfg(not(target_arch = "wasm32"))]
 OpenInstalledShijuSkills,
 #[cfg(not(target_arch = "wasm32"))]
 ToggleShijuSkillMenu,
 #[cfg(not(target_arch = "wasm32"))]
 PrepareNativeShijuSkill, AgentRecommendedPromptSelected(usize), RecommendedPromptMenuChanged(bool),
 ComposerCategoryMenuChanged(bool),
 ComposerCategorySelected(desktop_session::message::chat::input::popovers::ComposerScene, Option<usize>),
 ComposerPromptSelected(desktop_session::message::chat::input::popovers::ComposerScene, Option<usize>, usize),
 WorkSpacePickerClosed, WorkSpacePickerToggled, WorkSpacePickerQueryChanged(String), SwitchWorkSpacePressed(String), OpenFolderPressed,
 Batch(Vec<Message>),
}
