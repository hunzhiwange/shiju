mod files;

pub(crate) use self::files::asset_extension;
use self::files::{download_asset, job_index, read_job_refs, remember_job};
use super::ChatMessage;
use crate::app::{App, Message, chat_image_preview, state::ToastKind};
use desktop_session::message::chat::request::{MediaModelChoice, PendingMediaModel};
use gateway_endpoint::GatewayEndpoint;
use iced::Task;
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};
use vw_gateway_client::{
    GatewayClient,
    media::{
        ImageEditTurn, MediaApiError, MediaAsset, MediaAssetSource, MediaErrorCode, MediaJob, MediaJobId,
        MediaJobState, MediaModel, MediaModelSelection, MediaModels, MediaOperation, MediaResult,
        MediaSessionQuery,
    },
};

const POLL_INTERVAL: Duration = Duration::from_secs(2);
const MAX_POLL_FAILURES: u8 = 4;

#[derive(Default)]
pub(crate) struct State {
    epoch: u64,
    sessions: HashMap<String, Session>,
    picker_generation: u64,
    picker: Option<Picker>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PickerKey {
    epoch: u64,
    generation: u64,
    navigation: u64,
    session_id: Option<String>,
    project_path: Option<String>,
}

impl PickerKey {
    fn is_current(&self, app: &App) -> bool {
        self.epoch == app.media_jobs.epoch
            && self.navigation == app.session_state.session_view_cache.navigation_generation
            && self.session_id == app.session_state.active_session_id
            && self.project_path == app.navigation_tabs.project_path
            && app.session_state.input_popovers.media_shortcuts
            && app.media_jobs.picker.as_ref().is_some_and(|picker| picker.key == *self)
    }
}

struct Picker {
    key: PickerKey,
    operation: MediaOperation,
    catalog: Option<Result<Vec<MediaModel>, MediaApiError>>,
}

#[derive(Default)]
pub(crate) struct Session {
    jobs: HashMap<MediaJobId, JobEntry>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SessionKey {
    epoch: u64,
    session_id: String,
}

impl SessionKey {
    pub(crate) fn image_source(
        &self,
        id: MediaJobId,
        asset: &MediaAsset,
    ) -> chat_image_preview::Source {
        chat_image_preview::Source::Gateway {
            session_id: self.session_id.clone(),
            job_id: id,
            asset: asset.clone(),
        }
    }

    fn active(app: &App) -> Option<Self> {
        Some(Self {
            epoch: app.media_jobs.epoch,
            session_id: app.session_state.active_session_id.clone()?,
        })
    }

    fn is_active(&self, app: &App) -> bool {
        self.epoch == app.media_jobs.epoch
            && app.session_state.active_session_id.as_ref() == Some(&self.session_id)
    }

    fn query(&self) -> MediaSessionQuery {
        MediaSessionQuery { session_id: self.session_id.clone() }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct JobRef {
    pub(crate) id: MediaJobId,
    pub(crate) operation: MediaOperation,
}

pub(crate) struct JobEntry {
    pub(crate) reference: JobRef,
    pub(crate) snapshot: Option<MediaJob>,
    pub(crate) error: Option<&'static str>,
    pub(crate) canceling: bool,
    pub(crate) refreshing: bool,
    pub(crate) text_expanded: bool,
    failures: u8,
    previews: HashMap<String, iced::widget::image::Handle>,
    preview_pending: HashSet<String>,
    asset_busy: HashSet<(String, AssetAction)>,
    files: HashMap<String, Arc<tempfile::TempPath>>,
    saved_files: HashMap<String, PathBuf>,
}

impl JobEntry {
    fn new(reference: JobRef) -> Self {
        Self {
            reference,
            snapshot: None,
            error: None,
            canceling: false,
            refreshing: false,
            text_expanded: false,
            failures: 0,
            previews: HashMap::new(),
            preview_pending: HashSet::new(),
            asset_busy: HashSet::new(),
            files: HashMap::new(),
            saved_files: HashMap::new(),
        }
    }

    fn accept(&mut self, scope: &MediaSessionQuery, job: MediaJob) -> bool {
        if job.session_id != scope.session_id
            || job.id != self.reference.id
            || job.operation != self.reference.operation
            || self.snapshot.as_ref().is_some_and(|current| {
                current.updated_at_ms > job.updated_at_ms
                    || (terminal(&current.state) && current.state != job.state)
                    || matches!(
                        (&current.state, &job.state),
                        (MediaJobState::Running { .. }, MediaJobState::Submitted)
                    )
            })
        {
            return false;
        }
        self.snapshot = Some(job);
        self.error = None;
        self.failures = 0;
        true
    }

    pub(crate) fn result(&self) -> Option<&MediaResult> {
        match &self.snapshot.as_ref()?.state {
            MediaJobState::Succeeded { result } => Some(result),
            _ => None,
        }
    }

    pub(crate) fn can_cancel(&self) -> bool {
        !self.canceling && self.snapshot.as_ref().is_some_and(|job| !terminal(&job.state))
    }

    pub(crate) fn image_preview(
        &self,
        app: &App,
        key: &SessionKey,
        asset: &MediaAsset,
    ) -> Option<(chat_image_preview::Source, Option<iced::widget::image::Handle>)> {
        if !matches!(&asset.source, MediaAssetSource::Image { .. }) {
            return None;
        }
        let source = key.image_source(self.reference.id, asset);
        let handle = chat_image_preview::display_handle(app, &source)
            .or_else(|| self.previews.get(&asset.id).cloned());
        Some((source, handle))
    }

    fn queue_thumbnails(&mut self) -> Vec<MediaAsset> {
        let Some(MediaJob { state: MediaJobState::Succeeded { result }, .. }) = &self.snapshot else {
            return Vec::new();
        };
        result
            .assets
            .iter()
            .filter(|asset| {
                matches!(&asset.source, MediaAssetSource::Image { .. })
                    && !self.previews.contains_key(&asset.id)
                    && self.preview_pending.insert(asset.id.clone())
            })
            .cloned()
            .collect()
    }

    pub(crate) fn asset_action_busy(&self, asset_id: &str, action: AssetAction) -> bool {
        self.asset_busy.iter().any(|(id, active)| {
            id.as_str() == asset_id
                && (*active == action
                    || (matches!(action, AssetAction::Play | AssetAction::Reveal)
                        && matches!(*active, AssetAction::Play | AssetAction::Reveal)))
        })
    }
}

fn terminal(state: &MediaJobState) -> bool {
    matches!(
        state,
        MediaJobState::Succeeded { .. } | MediaJobState::Failed { .. } | MediaJobState::Canceled
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum AssetAction {
    Preview,
    Play,
    Save,
    Reveal,
}

pub(crate) fn asset_actions(asset: &MediaAsset) -> [AssetAction; 3] {
    [
        match &asset.source {
            MediaAssetSource::Image { .. } => AssetAction::Preview,
            MediaAssetSource::Stream => AssetAction::Play,
        },
        AssetAction::Save,
        AssetAction::Reveal,
    ]
}

#[derive(Clone, Debug)]
pub(crate) enum Event {
    OpenModelPicker(MediaOperation),
    BackFromModelPicker,
    ModelPickerLoaded(PickerKey, Result<MediaModels, MediaApiError>),
    ModelPicked { operation: MediaOperation, selection: Option<MediaModelSelection> },
    HistoryLoaded(SessionKey, Result<Vec<JobRef>, &'static str>),
    ToggleResultText(SessionKey, MediaJobId),
    Refresh(SessionKey, MediaJobId),
    Cancel(SessionKey, MediaJobId),
    Updated(SessionKey, MediaJobId, bool, Result<MediaJob, MediaApiError>),
    ThumbnailReady {
        key: SessionKey,
        id: MediaJobId,
        asset: MediaAsset,
        thumbnail: Option<iced::widget::image::Handle>,
    },
    Asset(SessionKey, MediaJobId, String, AssetAction),
    RevealFinished(SessionKey, bool),
    PlaybackFinished(SessionKey, bool),
    EditImage(SessionKey, MediaJobId, String),
    PickEditImage,
    EditImageFilePicked {
        epoch: u64,
        navigation: u64,
        session: Option<String>,
        path: Option<String>,
    },
    ClearImageEdit,
    AssetReady {
        key: SessionKey,
        id: MediaJobId,
        asset: String,
        action: AssetAction,
        result: Result<Option<LocalAsset>, &'static str>,
    },
}

#[derive(Clone, Debug)]
pub(crate) enum LocalAsset {
    Cached(Arc<tempfile::TempPath>),
    Saved(PathBuf),
}

pub(crate) fn message(event: Event) -> Message {
    Message::Chat(Box::new(ChatMessage::Media(event)))
}

pub(crate) fn model_picker(
    app: &App,
) -> Option<desktop_chat_input::input_panel::media_shortcuts::MediaModelPicker<'_>> {
    use desktop_chat_input::input_panel::media_shortcuts::{MediaModelCatalog, MediaModelPicker};

    let picker = app.media_jobs.picker.as_ref().filter(|picker| picker.key.is_current(app))?;
    let catalog = match &picker.catalog {
        None => MediaModelCatalog::Loading,
        Some(Err(error)) => MediaModelCatalog::Failed(catalog_error(*error)),
        Some(Ok(models)) => MediaModelCatalog::Ready(models),
    };
    Some(MediaModelPicker { operation: picker.operation, catalog })
}

pub(super) fn close_model_picker(app: &mut App) {
    app.media_jobs.picker = None;
}

pub(crate) fn draft_operation(app: &App) -> Option<MediaOperation> {
    runtime_operation(app.current_session_runtime_ref()?)
}

pub(crate) fn runtime_operation(runtime: &crate::app::state::SessionRuntimeState) -> Option<MediaOperation> {
    if runtime.acp_agent.is_some() || runtime.is_employee_chat() {
        return None;
    }
    if let Some(pending) = &runtime.pending_media_model {
        return Some(pending.selection.operation());
    }
    let (operation, prompt) = runtime.draft_media_prompt.as_ref()?;
    runtime.input_editor.text().contains(prompt.as_str()).then_some(*operation)
}

pub(crate) fn image_edit_draft(app: &App) -> Option<&ImageEditTurn> {
    let runtime = app.current_session_runtime_ref()?;
    if runtime.acp_agent.is_some() || runtime.is_employee_chat() {
        return None;
    }
    let pending = runtime.pending_media_model.as_ref()?;
    match &pending.selection {
        MediaModelChoice::EditImage(edit) => Some(edit),
        _ => None,
    }
}

pub(crate) fn local_edit_images(files: &[String]) -> impl Iterator<Item = (usize, &str)> {
    use desktop_session::message::chat::session::is_supported_image_attachment;

    files.iter().map(String::as_str).enumerate().filter(|(_, path)| {
        is_supported_image_attachment(path)
    })
}

pub(crate) fn image_edit_preview(
    app: &App,
    edit: &ImageEditTurn,
) -> Option<(chat_image_preview::Source, Option<iced::widget::image::Handle>)> {
    let (key, session) = active_session(app)?;
    session.jobs.values().find_map(|entry| {
        let asset = entry.result()?.assets.iter().find(|asset| asset.id == edit.asset_id)?;
        entry.image_preview(app, &key, asset)
    })
}

fn open_model_picker(app: &mut App, operation: MediaOperation) -> Task<Message> {
    app.media_jobs.picker_generation = app.media_jobs.picker_generation.wrapping_add(1);
    let key = PickerKey {
        epoch: app.media_jobs.epoch,
        generation: app.media_jobs.picker_generation,
        navigation: app.session_state.session_view_cache.navigation_generation,
        session_id: app.session_state.active_session_id.clone(),
        project_path: app.navigation_tabs.project_path.clone(),
    };
    app.media_jobs.picker = Some(Picker { key: key.clone(), operation, catalog: None });
    let endpoint = crate::app::config::gateway_client_endpoint();
    let project_id = key.project_path.as_ref().and_then(|path| {
        desktop_session::message::chat::lifecycle::inferred_project_id(
            app.workspace_state.project_id.as_deref(),
            path,
            app.workspace_state.project_sessions.get(path).into_iter().flatten(),
            app.session_state.sessions.iter(),
        )
    });
    let request_key = key.clone();
    let catalog_directory = crate::app::message::settings::model_catalog_directory(app);
    Task::perform(
        load_model_catalog(endpoint, operation, request_key, project_id, catalog_directory),
        move |result| message(Event::ModelPickerLoaded(key.clone(), result)),
    )
}

async fn load_model_catalog(
    endpoint: GatewayEndpoint,
    operation: MediaOperation,
    key: PickerKey,
    project_id: Option<String>,
    catalog_directory: Option<String>,
) -> Result<MediaModels, MediaApiError> {
    let unpaired_local = crate::app::config::is_native_loopback_gateway(&endpoint)
        && endpoint.tenant_scope() == &vw_api_transport::TenantScope::default()
        && endpoint
            .auth
            .as_ref()
            .and_then(|auth| auth.skey.as_deref())
            .is_none_or(|skey| skey.trim().is_empty());
    let client = gateway_client(endpoint)?;
    if unpaired_local {
        return client.provider_media_models(catalog_directory.as_deref(), Some(operation)).await;
    }
    if let Some(session_id) = key.session_id {
        if operation == MediaOperation::ImageUnderstand {
            return client.image_understanding_models(Some(&session_id), None).await;
        }
        return client.media_models(&MediaSessionQuery { session_id }).await;
    }
    let Some(path) = key.project_path else {
        if operation == MediaOperation::ImageUnderstand {
            return client.image_understanding_models(None, None).await;
        }
        return client.global_media_models().await;
    };
    let project_id = match project_id {
        Some(project_id) => project_id,
        None => {
            crate::app::message::project::helpers::resolve_gateway_project_id(&path)
                .await
                .map_err(|_| MediaApiError::Transport)?
        }
    };
    if operation == MediaOperation::ImageUnderstand {
        return client.image_understanding_models(None, Some(&project_id)).await;
    }
    client.media_models_for_project(&project_id).await
}

fn pick_model(
    app: &mut App,
    operation: MediaOperation,
    selection: Option<MediaModelSelection>,
) -> Task<Message> {
    let picker = app.media_jobs.picker.as_ref().filter(|picker| {
        picker.key.is_current(app) && picker.operation == operation
    });
    if !app.session_state.input_popovers.media_shortcuts {
        return Task::none();
    }
    let i18n = crate::app::i18n::I18n::new(app.general_settings.desktop_locale);
    let image_edit = (operation == MediaOperation::ImageEdit)
        .then(|| image_edit_draft(app).cloned())
        .flatten();
    let pick_image = operation == MediaOperation::ImageEdit
        && image_edit.is_none()
        && local_edit_images(&app.session_state.files).next().is_none();
    let (default_prompt, selected_prompt) = match operation {
        MediaOperation::ImageGenerate => ("帮我生成一张图片：", Some("请用 %s 生成一张图片：")),
        MediaOperation::VideoGenerate => ("帮我生成一段视频：", Some("请用 %s 生成一段视频：")),
        MediaOperation::ImageUnderstand => ("请分析我提供的图片：", None),
        MediaOperation::SpeechSynthesize => ("请把下面这段文字合成为语音：", None),
        MediaOperation::VideoUnderstand => ("请分析我提供的视频：", None),
        MediaOperation::AudioTranscribe => ("请转写我提供的音频或视频：", None),
        MediaOperation::ImageEdit => ("", None),
    };
    let default_prompt = if default_prompt.is_empty() { "" } else { i18n.__(default_prompt) };
    let previous_prompt = app
        .current_session_runtime_ref()
        .and_then(|runtime| {
            runtime
                .pending_media_model
                .as_ref()
                .map(|pending| &pending.prompt)
                .or_else(|| runtime.draft_media_prompt.as_ref().map(|(_, prompt)| prompt))
        })
        .cloned()
        .unwrap_or_else(|| default_prompt.to_owned());
    let (prompt, pending) = match selection {
        Some(selection) => {
            let Some(model) = picker
                .and_then(|picker| picker.catalog.as_ref()?.as_ref().ok())
                .and_then(|models| {
                    models.iter().find(|model| {
                        selection.operation == operation
                            && model.deployment_id == selection.deployment_id
                            && model.model_id == selection.model_id
                    })
                })
            else {
                return Task::none();
            };
            let prompt = selected_prompt.map_or_else(
                || default_prompt.to_owned(),
                |label| i18n.format(label, &[model.display_name.as_str().into()])
                    .expect("valid media prompt template"),
            );
            let selection = match image_edit {
                Some(mut edit) => {
                    edit.model = Some(selection);
                    MediaModelChoice::EditImage(edit)
                }
                None => MediaModelChoice::Selected(selection),
            };
            let pending = PendingMediaModel {
                selection,
                display_name: model.display_name.clone(),
                prompt: prompt.clone(),
            };
            (prompt, Some(pending))
        }
        None if operation == MediaOperation::ImageGenerate => (
            default_prompt.to_owned(),
            Some(PendingMediaModel {
                selection: MediaModelChoice::AutomaticImageGeneration,
                display_name: i18n.__("自动选择").to_owned(),
                prompt: default_prompt.to_owned(),
            }),
        ),
        None if operation == MediaOperation::VideoUnderstand => (
            default_prompt.to_owned(),
            Some(PendingMediaModel {
                selection: MediaModelChoice::AutomaticVideoUnderstanding,
                display_name: i18n.__("自动选择").to_owned(),
                prompt: default_prompt.to_owned(),
            }),
        ),
        None if operation.runs_in_chat_workflow() => (
            default_prompt.to_owned(),
            Some(PendingMediaModel {
                selection: match image_edit {
                    Some(mut edit) => {
                        edit.model = None;
                        MediaModelChoice::EditImage(edit)
                    }
                    None => MediaModelChoice::AutomaticWorkflow(operation),
                },
                display_name: i18n.__("自动选择").to_owned(),
                prompt: default_prompt.to_owned(),
            }),
        ),
        None => (default_prompt.to_owned(), None),
    };
    close_model_picker(app);
    let task = super::input::append_media_prompt(app, prompt, pending, Some(&previous_prompt));
    let runtime = app.current_session_runtime_mut();
    if runtime.pending_media_model.is_none() {
        runtime.draft_media_prompt = Some((operation, default_prompt.to_owned()));
    }
    runtime.task_mode_enabled = false;
    runtime.workflow_mode_enabled = false;
    if pick_image {
        Task::batch([task, pick_edit_image(app)])
    } else {
        task
    }
}

fn pick_edit_image(app: &App) -> Task<Message> {
    if local_edit_images(&app.session_state.files).next().is_some() {
        return Task::none();
    }
    let epoch = app.media_jobs.epoch;
    let navigation = app.session_state.session_view_cache.navigation_generation;
    let session = app.session_state.active_session_id.clone();
    Task::perform(
        async {
            rfd::AsyncFileDialog::new()
                .add_filter("Image", &["png", "jpg", "jpeg", "webp", "gif", "bmp"])
                .pick_file()
                .await
                .map(|file| file.path().to_string_lossy().into_owned())
        },
        move |path| message(Event::EditImageFilePicked {
            epoch, navigation, session: session.clone(), path,
        }),
    )
}

fn attach_edit_image(app: &mut App, path: String) -> Task<Message> {
    use crate::app::i18n::format::Message as LocalizedMessage;
    use desktop_session::message::chat::session::is_supported_image_attachment;

    if local_edit_images(&app.session_state.files).next().is_some() {
        return Task::none();
    }
    let (mut accepted, errors) =
        crate::app::message::project::helpers::collect_local_attachments(app, vec![path]);
    if let Some(path) = accepted.pop().filter(|path| is_supported_image_attachment(path)) {
        app.session_state.files.push(path);
        return Task::none();
    }
    if errors.is_empty() {
        return toast(app, "请选择支持的图片文件");
    }
    app.show_message_toast(
        ToastKind::Warning,
        LocalizedMessage::lines(
            errors.into_iter()
                .map(|error| LocalizedMessage::new(error.source, error.arguments))
                .collect(),
        ),
    )
}

fn session_mut<'a>(app: &'a mut App, key: &SessionKey) -> Option<&'a mut Session> {
    if key.epoch != app.media_jobs.epoch {
        return None;
    }
    Some(app.media_jobs.sessions.entry(key.session_id.clone()).or_default())
}

fn active_session(app: &App) -> Option<(SessionKey, &Session)> {
    let key = SessionKey::active(app)?;
    let session = app.media_jobs.sessions.get(&key.session_id)?;
    Some((key, session))
}

pub(crate) fn active_jobs(app: &App) -> Option<(SessionKey, Vec<&JobEntry>)> {
    let (key, session) = active_session(app)?;
    let mut jobs: Vec<_> = session.jobs.values().collect();
    jobs.sort_by_key(|entry| {
        (entry.snapshot.as_ref().map_or(u64::MAX, |job| job.created_at_ms), entry.reference.id)
    });
    (!jobs.is_empty()).then_some((key, jobs))
}

pub(crate) fn record_image_thumbnail(
    app: &mut App,
    source: &chat_image_preview::Source,
    thumbnail: iced::widget::image::Handle,
) {
    let chat_image_preview::Source::Gateway { session_id, job_id, asset } = source else {
        return;
    };
    if app.session_state.active_session_id.as_ref() != Some(session_id) {
        return;
    }
    let entry = app.media_jobs.sessions.get_mut(session_id).and_then(|s| s.jobs.get_mut(job_id));
    if let Some(entry) = entry
        && entry.result().is_some_and(|result| result.assets.contains(asset))
    {
        entry.previews.insert(asset.id.clone(), thumbnail);
    }
}

pub(crate) fn record_saved_path(app: &mut App, source: &chat_image_preview::Source, path: PathBuf) {
    let chat_image_preview::Source::Gateway { session_id, job_id, asset } = source else {
        return;
    };
    if app.session_state.active_session_id.as_ref() == Some(session_id)
        && let Some(entry) = app.media_jobs.sessions.get_mut(session_id).and_then(|s| s.jobs.get_mut(job_id))
        && entry.result().is_some_and(|result| result.assets.contains(asset))
    {
        entry.saved_files.insert(asset.id.clone(), path);
    }
}

pub(crate) fn gateway_changed(app: &mut App) -> Task<Message> {
    app.media_jobs = State { epoch: app.media_jobs.epoch.wrapping_add(1), ..State::default() };
    restore(app)
}

pub(super) fn track_tool_job(
    app: &mut App,
    request_id: u64,
    event: &gateway_chat_stream::GatewayChatToolEvent,
) -> Task<Message> {
    use gateway_chat_stream::{GatewayChatToolEventKind, GatewayChatToolStatus};

    if !matches!(event.name.as_str(), "media_submit" | "media_status")
        || event.kind != GatewayChatToolEventKind::Complete
        || event.status != GatewayChatToolStatus::Completed
    {
        return Task::none();
    }
    let Some(session_id) = app.find_session_by_request_id(request_id) else {
        return Task::none();
    };
    let metadata = event.payload.get("metadata");
    let single = metadata.and_then(|value| value.get("media_job"));
    let batch = metadata.and_then(|value| value.get("media_jobs")).and_then(serde_json::Value::as_array);
    let mut references: Vec<JobRef> = single.into_iter().chain(batch.into_iter().flatten())
        .filter(|job| job.get("session_id").and_then(serde_json::Value::as_str) == Some(session_id.as_str()))
        .filter_map(|job| serde_json::from_value(job.clone()).ok())
        .collect();
    if single.is_none() && batch.is_none()
        && let Some(job) = event.payload.get("output")
            .and_then(serde_json::Value::as_str)
            .and_then(|output| serde_json::from_str::<MediaJob>(output).ok())
            .filter(|job| job.session_id == session_id)
    {
        references.push(JobRef { id: job.id, operation: job.operation });
    }
    if references.is_empty() {
        return Task::none();
    }
    let key = SessionKey { epoch: app.media_jobs.epoch, session_id };
    let session = app.media_jobs.sessions.entry(key.session_id.clone()).or_default();
    let new_ids: Vec<_> = references.into_iter().filter_map(|reference| {
        if let std::collections::hash_map::Entry::Vacant(entry) = session.jobs.entry(reference.id) {
            entry.insert(JobEntry::new(reference));
            Some(reference.id)
        } else {
            None
        }
    }).collect();
    Task::batch(new_ids.into_iter().map(|id| fetch_job(app, key.clone(), id, false, Duration::ZERO)))
}

pub(crate) fn restore(app: &mut App) -> Task<Message> {
    let Some(key) = SessionKey::active(app) else { return Task::none() };
    let endpoint = crate::app::config::gateway_client_endpoint();
    let index = job_index(&endpoint, &key.session_id).filter(|path| path.is_dir());
    let has_active_entries =
        active_session(app).is_some_and(|(_, session)| !session.jobs.is_empty());
    if index.is_some() || has_active_entries {
        Task::perform(
            async move {
                let result = tokio::task::spawn_blocking(move || {
                    index.map_or(Ok(vec![]), |path| {
                        read_job_refs(&path).map_err(|_| "无法读取媒体任务历史")
                    })
                })
                .await
                .unwrap_or(Err("无法读取媒体任务历史"));
                Event::HistoryLoaded(key, result)
            },
            message,
        )
    } else {
        Task::none()
    }
}

fn continue_poll(app: &mut App, key: SessionKey, id: MediaJobId) -> Task<Message> {
    if !key.is_active(app) {
        return Task::none();
    }
    let Some(entry) = session_mut(app, &key).and_then(|session| session.jobs.get(&id)) else {
        return Task::none();
    };
    if entry.canceling
        || entry.failures >= MAX_POLL_FAILURES
        || entry.snapshot.as_ref().is_some_and(|job| {
            terminal(&job.state) || job.state == MediaJobState::SubmissionUnknown
        })
    {
        return Task::none();
    }
    fetch_job(app, key, id, false, POLL_INTERVAL)
}

fn fetch_job(
    app: &mut App,
    key: SessionKey,
    id: MediaJobId,
    cancel: bool,
    delay: Duration,
) -> Task<Message> {
    if !key.is_active(app) {
        return Task::none();
    }
    let Some(entry) = session_mut(app, &key).and_then(|session| session.jobs.get_mut(&id)) else {
        return Task::none();
    };
    if (cancel && !entry.can_cancel()) || (!cancel && entry.refreshing) {
        return Task::none();
    }
    if cancel {
        entry.canceling = true;
    } else {
        entry.refreshing = true;
        if delay.is_zero() {
            entry.failures = 0;
        }
    }
    let reference = entry.reference;
    let endpoint = crate::app::config::gateway_client_endpoint();
    Task::perform(
        async move {
            if !delay.is_zero() {
                tokio::time::sleep(delay).await;
            }
            let result = match gateway_client(endpoint) {
                Ok(client) => request_update(&client, &key.query(), reference, cancel).await,
                Err(error) => Err(error),
            };
            Event::Updated(key, id, cancel, result)
        },
        message,
    )
}

async fn request_update(
    client: &GatewayClient,
    scope: &MediaSessionQuery,
    reference: JobRef,
    cancel: bool,
) -> Result<MediaJob, MediaApiError> {
    let job = if cancel {
        client.media_cancel(scope, reference.id).await?
    } else {
        client.media_job(scope, reference.id).await?
    };
    if job.operation != reference.operation {
        return Err(MediaApiError::InvalidResponse);
    }
    Ok(job)
}

fn updated(
    app: &mut App,
    key: SessionKey,
    id: MediaJobId,
    cancel: bool,
    result: Result<MediaJob, MediaApiError>,
) -> Task<Message> {
    let active = key.is_active(app);
    let Some(entry) = session_mut(app, &key).and_then(|session| session.jobs.get_mut(&id)) else {
        return Task::none();
    };
    if cancel {
        entry.canceling = false;
    } else {
        entry.refreshing = false;
    }
    let mut remember = None;
    let mut thumbnails = Vec::new();
    match result {
        Ok(job) => {
            let first_snapshot = entry.snapshot.is_none();
            if entry.accept(&key.query(), job) {
                if first_snapshot {
                    remember = Some(entry.reference);
                }
                if active {
                    thumbnails = entry.queue_thumbnails();
                }
            }
        }
        Err(error) if cancel => {
            let notice =
                if key.is_active(app) { toast(app, api_error(error)) } else { Task::none() };
            return Task::batch([notice, continue_poll(app, key, id)]);
        }
        Err(error) => {
            if matches!(
                error,
                MediaApiError::Service(
                    MediaErrorCode::Unauthorized
                        | MediaErrorCode::Forbidden
                        | MediaErrorCode::NotFound
                )
            ) {
                entry.snapshot = None;
                entry.previews.clear();
                entry.files.clear();
                entry.saved_files.clear();
            }
            entry.error = Some(api_error(error));
            entry.failures = if matches!(
                error,
                MediaApiError::Service(MediaErrorCode::Unauthorized | MediaErrorCode::Forbidden)
            ) {
                MAX_POLL_FAILURES
            } else {
                entry.failures.saturating_add(1)
            };
        }
    }
    let persist = remember
        .and_then(|reference| {
            let endpoint = crate::app::config::gateway_client_endpoint();
            job_index(&endpoint, &key.session_id).map(|index| (index, reference))
        })
        .map_or_else(Task::none, |(index, reference)| {
            Task::perform(
                async move {
                    if !matches!(
                        tokio::task::spawn_blocking(move || remember_job(&index, reference)).await,
                        Ok(Ok(()))
                    ) {
                        tracing::warn!("Could not save media job reference");
                    }
                },
                |()| Message::None,
            )
        });
    let previews = load_thumbnails(&key, id, thumbnails);
    Task::batch([continue_poll(app, key, id), persist, previews])
}

fn load_thumbnails(key: &SessionKey, id: MediaJobId, assets: Vec<MediaAsset>) -> Task<Message> {
    if assets.is_empty() {
        return Task::none();
    }
    let endpoint = crate::app::config::gateway_client_endpoint();
    Task::batch(assets.into_iter().map(|asset| {
        let source = key.image_source(id, &asset);
        let key = key.clone();
        let endpoint = endpoint.clone();
        Task::perform(
            async move {
                let thumbnail = chat_image_preview::storage::load_thumbnail(source, endpoint)
                    .await
                    .ok();
                Event::ThumbnailReady { key, id, asset, thumbnail }
            },
            message,
        )
    }))
}

fn asset_task(
    app: &mut App,
    key: SessionKey,
    id: MediaJobId,
    asset_id: String,
    action: AssetAction,
) -> Task<Message> {
    if !key.is_active(app) {
        return Task::none();
    }
    let Some(entry) = session_mut(app, &key).and_then(|session| session.jobs.get_mut(&id)) else {
        return Task::none();
    };
    let Some(asset) = entry
        .result()
        .and_then(|result| result.assets.iter().find(|asset| asset.id == asset_id))
        .cloned()
    else {
        return Task::none();
    };
    if !asset_actions(&asset).contains(&action) {
        return Task::none();
    }
    if action == AssetAction::Preview {
        return Task::done(chat_image_preview::open(key.image_source(id, &asset)));
    }
    #[cfg(target_os = "macos")]
    if action == AssetAction::Play && asset.mime.eq_ignore_ascii_case("video/mp4") {
        use crate::app::chat_video::{self, Event, Source};
        return chat_video::update(app, Event::Open(Source::Asset { job: id, asset }));
    }
    if entry.asset_action_busy(&asset_id, action) {
        return Task::none();
    }
    entry.asset_busy.insert((asset_id.clone(), action));
    let saved = entry.saved_files.get(&asset_id).cloned();
    let cached = entry.files.get(&asset_id).cloned();
    let endpoint = crate::app::config::gateway_client_endpoint();
    Task::perform(
        async move {
            let result = match action {
                AssetAction::Save => save_asset(endpoint, &key, id, &asset).await,
                AssetAction::Play | AssetAction::Reveal => {
                    let path = if action == AssetAction::Reveal {
                        saved.filter(|path| path.is_file()).or_else(|| {
                            chat_image_preview::storage::edited_path(
                                &key.image_source(id, &asset),
                                &endpoint,
                            )
                            .filter(|path| path.is_file())
                        })
                    } else {
                        None
                    };
                    if let Some(path) = path {
                        Ok(Some(LocalAsset::Saved(path)))
                    } else if let Some(file) = cached.filter(|file| file.is_file()) {
                        Ok(Some(LocalAsset::Cached(file)))
                    } else {
                        cache_asset(endpoint, &key.query(), id, &asset).await.map(Some)
                    }
                }
                AssetAction::Preview => unreachable!("previews open before materializing files"),
            };
            Event::AssetReady { key, id, asset: asset_id, action, result }
        },
        message,
    )
}

fn begin_image_edit(app: &mut App, key: SessionKey, id: MediaJobId, asset_id: String) -> Task<Message> {
    let Some((active, session)) = active_session(app) else { return Task::none() };
    if active != key || !session.jobs.get(&id).and_then(JobEntry::result).is_some_and(|result| {
        result.assets.iter().any(|asset| {
            asset.id == asset_id && matches!(&asset.source, MediaAssetSource::Image { .. })
        })
    }) {
        return Task::none();
    }
    let runtime = app.current_session_runtime();
    if runtime.acp_agent.is_some() || runtime.is_employee_chat() {
        return Task::none();
    }
    let previous_prompt = runtime.pending_media_model.as_ref().map(|pending| pending.prompt.as_str())
        .or_else(|| runtime.draft_media_prompt.as_ref().map(|(_, prompt)| prompt.as_str()));
    let i18n = crate::app::i18n::I18n::new(app.general_settings.desktop_locale);
    let pending = PendingMediaModel {
        selection: MediaModelChoice::EditImage(ImageEditTurn { asset_id, model: None }),
        display_name: i18n.__("改图").to_owned(),
        prompt: String::new(),
    };
    close_model_picker(app);
    app.popover_visibility.model = false;
    let task = super::input::append_media_prompt(app, String::new(), Some(pending), previous_prompt);
    let runtime = app.current_session_runtime_mut();
    runtime.task_mode_enabled = false;
    runtime.workflow_mode_enabled = false;
    let thumbnails = session_mut(app, &key)
        .and_then(|session| session.jobs.get_mut(&id))
        .map_or_else(Vec::new, JobEntry::queue_thumbnails);
    Task::batch([task, load_thumbnails(&key, id, thumbnails)])
}

async fn save_asset(
    endpoint: GatewayEndpoint,
    key: &SessionKey,
    id: MediaJobId,
    asset: &MediaAsset,
) -> Result<Option<LocalAsset>, &'static str> {
    if matches!(&asset.source, MediaAssetSource::Image { .. })
        && let Some(image) = chat_image_preview::storage::saved_download(
            &key.image_source(id, asset), &endpoint,
        ).await?
    {
        return chat_image_preview::storage::download(image, None)
            .await
            .map(|path| path.map(LocalAsset::Saved));
    }
    let name = format!("shiju-{}.{}", asset.id, asset_extension(&asset.mime));
    let Some(file) = rfd::AsyncFileDialog::new().set_file_name(name).save_file().await else {
        return Ok(None);
    };
    let client = gateway_client(endpoint).map_err(api_error)?;
    let destination = file.path().to_path_buf();
    let file = download_asset(&client, &key.query(), id, asset, destination.parent()).await?;
    file.persist(&destination).map_err(|_| "无法写入媒体文件")?;
    Ok(Some(LocalAsset::Saved(destination)))
}

async fn cache_asset(
    endpoint: GatewayEndpoint,
    scope: &MediaSessionQuery,
    id: MediaJobId,
    asset: &MediaAsset,
) -> Result<LocalAsset, &'static str> {
    cache_asset_file(endpoint, scope, id, asset).await.map(LocalAsset::Cached)
}

pub(crate) async fn cache_asset_file(
    endpoint: GatewayEndpoint,
    scope: &MediaSessionQuery,
    id: MediaJobId,
    asset: &MediaAsset,
) -> Result<Arc<tempfile::TempPath>, &'static str> {
    let directory = crate::app::project_dirs().map(|dirs| dirs.cache_dir().join("media-files"));
    if let Some(directory) = &directory {
        tokio::fs::create_dir_all(directory).await.map_err(|_| "无法写入媒体文件")?;
    }
    let client = gateway_client(endpoint).map_err(api_error)?;
    let file = download_asset(&client, scope, id, asset, directory.as_deref()).await?;
    Ok(Arc::new(file.into_temp_path()))
}

fn reveal_media_file(key: SessionKey, path: PathBuf) -> Task<Message> {
    let endpoint = crate::app::config::gateway_client_endpoint();
    Task::perform(
        async move {
            desktop_config::config_file_manager::reveal_gateway_path(
                &endpoint, path.to_str().ok_or("无效的本机文件路径")?,
            ).await
        },
        move |result| message(Event::RevealFinished(key.clone(), result.is_ok())),
    )
}

pub(super) fn update(app: &mut App, event: Event) -> Task<Message> {
    match event {
        Event::OpenModelPicker(operation) => {
            if !app.session_state.input_popovers.media_shortcuts
                || desktop_chat_input::input_panel::media_shortcuts::model_label(operation).is_none()
            {
                return Task::none();
            }
            open_model_picker(app, operation)
        }
        Event::BackFromModelPicker => {
            close_model_picker(app);
            Task::none()
        }
        Event::ModelPickerLoaded(key, result) => {
            if key.is_current(app)
                && let Some(picker) = app.media_jobs.picker.as_mut()
            {
                picker.catalog = Some(result.map(|catalog| {
                    catalog
                        .models
                        .into_iter()
                        .filter(|model| model.operations.contains(&picker.operation))
                        .collect()
                }));
            }
            Task::none()
        }
        Event::ModelPicked { operation, selection } => pick_model(app, operation, selection),
        Event::HistoryLoaded(key, result) => {
            if !key.is_active(app) {
                return Task::none();
            }
            let refs = match result {
                Ok(refs) => refs,
                Err(error) => return toast(app, error),
            };
            let Some(session) = session_mut(app, &key) else { return Task::none() };
            for reference in refs {
                session.jobs.entry(reference.id).or_insert_with(|| JobEntry::new(reference));
            }
            let ids: Vec<_> = session.jobs.keys().copied().collect();
            Task::batch(
                ids.into_iter().map(|id| fetch_job(app, key.clone(), id, false, Duration::ZERO)),
            )
        }
        Event::ToggleResultText(key, id) => {
            if key.is_active(app)
                && let Some(entry) =
                    session_mut(app, &key).and_then(|session| session.jobs.get_mut(&id))
                && entry.result().is_some_and(|result| result.text.is_some())
            {
                entry.text_expanded = !entry.text_expanded;
            }
            Task::none()
        }
        Event::Refresh(key, id) => fetch_job(app, key, id, false, Duration::ZERO),
        Event::Cancel(key, id) => fetch_job(app, key, id, true, Duration::ZERO),
        Event::Updated(key, id, cancel, result) => updated(app, key, id, cancel, result),
        Event::ThumbnailReady { key, id, asset, thumbnail } => {
            let Some(entry) = session_mut(app, &key).and_then(|session| session.jobs.get_mut(&id))
            else {
                return Task::none();
            };
            entry.preview_pending.remove(&asset.id);
            if let Some(thumbnail) = thumbnail
                && entry.result().is_some_and(|result| result.assets.contains(&asset))
            {
                entry.previews.entry(asset.id).or_insert(thumbnail);
            }
            Task::none()
        }
        Event::Asset(key, id, asset, action) => asset_task(app, key, id, asset, action),
        Event::RevealFinished(key, false) if key.is_active(app) => {
            toast(app, "无法打开媒体文件所在位置")
        }
        Event::PlaybackFinished(key, false) if key.is_active(app) => return toast(app, "无法播放媒体文件"),
        Event::PlaybackFinished(..) | Event::RevealFinished(..) => Task::none(),
        Event::EditImage(key, id, asset_id) => begin_image_edit(app, key, id, asset_id),
        Event::PickEditImage if draft_operation(app) == Some(MediaOperation::ImageEdit)
            && image_edit_draft(app).is_none() => pick_edit_image(app),
        Event::EditImageFilePicked { epoch, navigation, session, path: Some(path) }
            if epoch == app.media_jobs.epoch
                && navigation == app.session_state.session_view_cache.navigation_generation
                && session == app.session_state.active_session_id
                && draft_operation(app) == Some(MediaOperation::ImageEdit)
                && image_edit_draft(app).is_none() => attach_edit_image(app, path),
        Event::PickEditImage | Event::EditImageFilePicked { .. } => Task::none(),
        Event::ClearImageEdit if draft_operation(app) == Some(MediaOperation::ImageEdit) => {
            close_model_picker(app);
            app.popover_visibility.model = false;
            super::input::append_media_prompt(app, String::new(), None, None)
        }
        Event::ClearImageEdit => Task::none(),
        Event::AssetReady { key, id, asset, action, result } => {
            let active = key.is_active(app);
            let Some(entry) = session_mut(app, &key).and_then(|session| session.jobs.get_mut(&id))
            else {
                return Task::none();
            };
            entry.asset_busy.remove(&(asset.clone(), action));
            if entry
                .result()
                .is_none_or(|result| !result.assets.iter().any(|item| item.id == asset))
            {
                return Task::none();
            }
            match result {
                Ok(Some(LocalAsset::Saved(path))) if action == AssetAction::Save => {
                    entry.saved_files.insert(asset, path);
                }
                Ok(Some(LocalAsset::Saved(path))) if active && action == AssetAction::Reveal => {
                    return reveal_media_file(key, path);
                }
                Ok(Some(LocalAsset::Cached(file))) => {
                    let path: &Path = file.as_ref().as_ref();
                    let path = path.to_path_buf();
                    entry.files.insert(asset, file);
                    if active {
                        match action {
                            AssetAction::Reveal => return reveal_media_file(key, path),
                            AssetAction::Play => {
                                let endpoint = crate::app::config::gateway_client_endpoint();
                                return Task::perform(async move {
                                    desktop_config::config_file_manager::open_gateway_file(
                                        &endpoint, path.to_str().ok_or("无效的本机文件路径")?,
                                    ).await
                                }, move |result| message(Event::PlaybackFinished(key.clone(), result.is_ok())));
                            }
                            _ => {}
                        }
                    }
                }
                Err(error) if active => return toast(app, error),
                _ => {}
            }
            Task::none()
        }
    }
}

pub(crate) fn operation_label(operation: MediaOperation) -> &'static str {
    match operation {
        MediaOperation::ImageGenerate => "生图",
        MediaOperation::ImageEdit => "改图",
        MediaOperation::VideoGenerate => "生视频",
        MediaOperation::SpeechSynthesize => "生语音",
        MediaOperation::AudioTranscribe => "识语音",
        MediaOperation::ImageUnderstand => "识图",
        MediaOperation::VideoUnderstand => "理解视频",
    }
}

fn gateway_client(endpoint: GatewayEndpoint) -> Result<GatewayClient, MediaApiError> {
    GatewayClient::new(endpoint).map_err(|_| MediaApiError::Transport)
}

fn toast(app: &mut App, error: &'static str) -> Task<Message> {
    app.show_localized_toast(ToastKind::Error, error, vec![])
}

pub(crate) fn service_error(error: MediaErrorCode) -> &'static str {
    match error {
        MediaErrorCode::Unauthorized | MediaErrorCode::Forbidden => "无法访问此媒体任务",
        MediaErrorCode::NotFound => "找不到媒体任务或文件",
        MediaErrorCode::PayloadTooLarge => "媒体输入或产物超出大小限制",
        MediaErrorCode::UnsupportedMedia => "网关不支持此媒体格式",
        MediaErrorCode::Backpressure => "媒体服务繁忙，请稍后重试",
        MediaErrorCode::InvalidRequest => "网关拒绝了媒体请求",
        MediaErrorCode::Conflict => "媒体任务状态已变化，请刷新",
        MediaErrorCode::UpstreamFailed => "媒体供应商处理失败",
        MediaErrorCode::Unavailable => "媒体服务暂不可用",
    }
}

fn api_error(error: MediaApiError) -> &'static str {
    match error {
        MediaApiError::Service(error) => service_error(error),
        MediaApiError::Transport => "无法连接媒体网关",
        MediaApiError::InvalidResponse => "媒体网关响应无效",
        MediaApiError::SubmissionUnknown { .. } => "媒体任务提交结果未知，正在查询",
    }
}

pub(crate) fn catalog_error(error: MediaApiError) -> &'static str {
    match error {
        MediaApiError::Service(MediaErrorCode::Unauthorized | MediaErrorCode::Forbidden) => {
            "当前网关拒绝读取媒体模型目录。"
        }
        MediaApiError::Service(MediaErrorCode::NotFound) => "找不到媒体模型目录对应的会话或项目。",
        MediaApiError::Service(MediaErrorCode::Backpressure | MediaErrorCode::Unavailable)
        | MediaApiError::Transport
        | MediaApiError::InvalidResponse => api_error(error),
        _ => "无法加载媒体模型",
    }
}

#[cfg(test)]
#[path = "media_jobs_tests.rs"]
mod media_jobs_tests;
