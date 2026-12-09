//! Authenticated, session-scoped media jobs and bounded result delivery.

mod attachment;
mod deployments;
mod frames;
pub(super) mod image_followup;
pub(super) mod image_turn;
mod transcription;
mod video_turn;

use std::{
    collections::BTreeMap,
    io::{Read, Write},
    net::SocketAddr,
    path::PathBuf,
    sync::OnceLock,
};

use agent_gateway::api::{
    auth::extract_auth_skey,
    media::{
        MAX_MEDIA_ASSET_BYTES, MAX_MEDIA_SUBMIT_BYTES, MAX_MEDIA_UPLOAD_BYTES, MEDIA_ASSET_ROUTE,
        MEDIA_JOB_ROUTE, MEDIA_JOBS_PATH, MEDIA_MODELS_PATH, MediaAsset, MediaAssetSource,
        MediaErrorCode as Code, MediaInput, MediaJob, MediaJobId, MediaJobScope, MediaJobState,
        MediaJobStore, MediaModel, MediaModels, MediaOperation, MediaProviderCatalogQuery,
        MediaReservation, MediaResult, MediaSessionQuery, MediaSubmit, bounded_media_asset_stream,
        media_error_response,
    },
};
use agent_multimodal::assets::{ImageAssetScope, ImageAssetStore};
use axum::{
    Extension, Json, Router,
    body::{Body, Bytes},
    extract::{
        ConnectInfo, DefaultBodyLimit, FromRequest, Path, Query, Request, rejection::QueryRejection,
    },
    http::{HeaderMap, StatusCode, Uri, header},
    middleware::{Next, from_fn},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use llm_runtime::aisdk::media::{MediaFailure, MediaFile, MediaOutput, transcription_extension};
use sha2::{Digest, Sha256};
use tokio::{io::AsyncReadExt, sync::Semaphore};
use tokio_util::sync::CancellationToken;
use vw_api_transport::TenantScope;

use deployments::Route;

const MAX_ACTIVE_WORKERS: usize = 4;
const MAX_ASSET_READERS: usize = 8;

static WORKERS: Semaphore = Semaphore::const_new(MAX_ACTIVE_WORKERS);
static READERS: Semaphore = Semaphore::const_new(MAX_ASSET_READERS);
static REQUESTS: Semaphore = Semaphore::const_new(MAX_ACTIVE_WORKERS);

/// Installed only on a direct loopback listener with tunneling disabled.
#[derive(Clone, Copy)]
pub(crate) struct LocalMediaCatalog;

/// Installed on a direct loopback listener for native clients of the same OS user.
#[derive(Clone)]
pub(crate) struct LocalMediaAccess(String);

impl LocalMediaAccess {
    #[cfg(any(unix, windows))]
    pub(crate) fn issue(address: SocketAddr) -> std::io::Result<Self> {
        gateway_http::local_media::issue(address)
            .map(|credential| Self(gateway_pairing::pairing::hash_skey(&credential)))
    }
}

pub(super) fn local_principal(
    tenant: &TenantScope,
    access: Option<&LocalMediaAccess>,
    peer: Option<Extension<ConnectInfo<SocketAddr>>>,
    uri: &Uri,
    headers: &HeaderMap,
) -> Option<[u8; 32]> {
    #[cfg(not(any(unix, windows)))]
    return None;

    #[cfg(any(unix, windows))]
    {
        use gateway_pairing::pairing::{constant_time_eq, hash_skey};

        let access = access?;
        if headers.contains_key(header::AUTHORIZATION)
            || headers.contains_key(header::ORIGIN)
            || gateway_types::tenant_scope::user_id(headers).ok()?.as_ref()
                != vw_api_transport::DEFAULT_USER_ID
            || !gateway_provider::is_local_catalog_request(
                tenant, Some(Extension(gateway_provider::LocalProviderCatalog)), peer, uri, headers,
            )
        {
            return None;
        }
        let mut credentials = headers.get_all(gateway_http::local_media::HEADER).iter();
        let credential = credentials.next()?.to_str().ok()?;
        if credentials.next().is_some() || credential.len() != 64
            || !constant_time_eq(&access.0, &hash_skey(credential))
        {
            return None;
        }
        // One owner for this OS user's media store, independent of the listener port.
        Some(native_media_principal())
    }
}

pub(crate) fn router<S: Clone + Send + Sync + 'static>() -> Router<S> {
    let api_path = |path: &'static str| path.strip_prefix("/api").expect("media contract prefix");
    Router::new()
        .route(
            api_path(MEDIA_JOBS_PATH),
            post(submit).layer(DefaultBodyLimit::max(MAX_MEDIA_SUBMIT_BYTES)),
        )
        .route(api_path(MEDIA_JOB_ROUTE), get(job).delete(cancel))
        .route(api_path(MEDIA_ASSET_ROUTE), get(asset))
        .route_layer(from_fn(authenticate))
        .route(api_path(MEDIA_MODELS_PATH), get(models))
}

#[derive(Clone)]
pub(crate) struct Identity {
    tenant: TenantScope,
    principal: [u8; 32],
}

async fn authenticate(
    Extension(tenant): Extension<TenantScope>,
    mut request: Request,
    next: Next,
) -> Response {
    let local = local_principal(
        &tenant,
        request.extensions().get::<LocalMediaAccess>(),
        request.extensions().get::<ConnectInfo<SocketAddr>>().cloned().map(Extension),
        request.uri(),
        request.headers(),
    );
    match authenticate_request(tenant, request.headers(), local).await {
        Ok(identity) => {
            request.extensions_mut().insert(identity);
            next.run(request).await
        }
        Err(code) => media_error_response(code),
    }
}

pub(crate) async fn authenticate_headers(
    tenant: TenantScope,
    headers: &HeaderMap,
) -> Result<Identity, Code> {
    authenticate_request(tenant, headers, None).await
}

pub(super) async fn authenticate_request(
    tenant: TenantScope,
    headers: &HeaderMap,
    local: Option<[u8; 32]>,
) -> Result<Identity, Code> {
    let token = match headers.get_all(header::AUTHORIZATION).iter().count() {
        1 => Some(extract_auth_skey(headers).ok_or(Code::Unauthorized)?),
        0 if local.is_some() => None,
        _ => return Err(Code::Unauthorized),
    };
    let config = agent_config::runtime::get_global_for_tenant(&tenant)
        .await
        .map_err(|_| Code::Unavailable)?;
    if !config.gateway.auth_enabled && let (None, Some(principal)) = (token, local) {
        return Ok(Identity { tenant, principal });
    }
    let token = token.ok_or(Code::Unauthorized)?;
    let guard = gateway_pairing::pairing::PairingGuard::from_skeys(
        config.gateway.auth_enabled,
        &config.gateway.skeys,
    );
    if !guard.auth_enabled() || !guard.is_authenticated(token) {
        return Err(Code::Unauthorized);
    }
    Ok(Identity { tenant, principal: Sha256::digest(token.as_bytes()).into() })
}

struct MediaContext {
    scope: MediaJobScope,
    image_scope: ImageAssetScope,
    session_id: String,
    directory: String,
}

fn native_media_principal() -> [u8; 32] {
    Sha256::digest(b"shiju:media:local-owner:v1").into()
}

impl Identity {
    pub(crate) fn principal(&self) -> [u8; 32] {
        self.principal
    }

    fn from_tool_context(
        context: &crate::tools::ToolUseContext,
    ) -> Result<(Self, &tokio::runtime::Handle), Code> {
        let (principal, runtime) = context.media_authority().ok_or(Code::Unauthorized)?;
        Ok((Self { tenant: context.tenant_scope(), principal: *principal }, runtime))
    }

    async fn session(&self, session: MediaSessionQuery) -> Result<MediaContext, Code> {
        let scope = MediaJobScope::new(&self.tenant, self.principal, session.clone())?;
        let info = super::voice::Host::load_session(self.tenant.clone(), session.session_id)
            .await
            .map_err(|_| Code::Unavailable)?
            .ok_or(Code::NotFound)?;
        let image_scope = ImageAssetScope::from_request_context(Some(&info.project_id), &info.id)
            .map_err(|_| Code::Unavailable)?;
        Ok(MediaContext { scope, image_scope, session_id: info.id, directory: info.directory })
    }
}
use gateway_voice::host::VoiceHost as _;

struct Storage {
    jobs: MediaJobStore,
    images: ImageAssetStore,
    streams: PathBuf,
}

fn storage() -> Result<&'static Storage, Code> {
    static STORAGE: OnceLock<Storage> = OnceLock::new();
    static OPEN: parking_lot::Mutex<()> = parking_lot::const_mutex(());
    if let Some(storage) = STORAGE.get() {
        return Ok(storage);
    }
    let _open = OPEN.lock();
    if let Some(storage) = STORAGE.get() {
        return Ok(storage);
    }
    let media = crate::global::paths().data.join("media");
    let streams = media.join("assets");
    let mut directory = std::fs::DirBuilder::new();
    directory.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt as _;
        directory.mode(0o700);
    }
    directory.create(&streams).map_err(|_| Code::Unavailable)?;
    let jobs = MediaJobStore::open(&media.join("jobs.sqlite3"))?;
    Ok(STORAGE.get_or_init(|| Storage {
        jobs,
        images: ImageAssetStore::from_global_paths(),
        streams,
    }))
}

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, Code> + Send + 'static,
) -> Result<T, Code> {
    tokio::task::spawn_blocking(work).await.map_err(|_| Code::Unavailable)?
}

fn respond<T: IntoResponse>(result: Result<T, Code>) -> Response {
    let mut response = match result {
        Ok(value) => value.into_response(),
        Err(code) => media_error_response(code),
    };
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, header::HeaderValue::from_static("no-store"));
    response
}

fn query_session(
    query: Result<Query<MediaSessionQuery>, QueryRejection>,
) -> Result<MediaSessionQuery, Code> {
    query.map(|Query(query)| query).map_err(|_| Code::InvalidRequest)
}

#[derive(serde::Deserialize)]
struct CatalogQuery {
    session_id: Option<String>,
    project_id: Option<String>,
    operation: Option<MediaOperation>,
    #[serde(default)]
    global: bool,
}

fn is_unpaired_local_catalog(
    query: &Result<Query<CatalogQuery>, QueryRejection>,
    tenant: &TenantScope,
    local: Option<Extension<LocalMediaCatalog>>,
    peer: Option<Extension<ConnectInfo<SocketAddr>>>,
    headers: &HeaderMap,
) -> bool {
    matches!(query, Ok(Query(CatalogQuery { global: true, session_id: None, project_id: None, .. })))
        && tenant == &TenantScope::default()
        && local.is_some()
        && peer.is_some_and(|Extension(ConnectInfo(peer))| peer.ip().is_loopback())
        && !headers.contains_key(header::AUTHORIZATION)
        && !headers.keys().any(|key| {
            key == header::FORWARDED || key.as_str().starts_with("x-forwarded-")
        })
}

async fn models(
    Extension(tenant): Extension<TenantScope>,
    local: Option<Extension<LocalMediaCatalog>>,
    access: Option<Extension<LocalMediaAccess>>,
    peer: Option<Extension<ConnectInfo<SocketAddr>>>,
    uri: Uri,
    headers: HeaderMap,
    query: Result<Query<CatalogQuery>, QueryRejection>,
) -> Response {
    respond(
        async {
            use vw_api_transport::id::{ProjectId, ProjectScope};

            let identity = if is_unpaired_local_catalog(&query, &tenant, local, peer, &headers) {
                let config = agent_config::runtime::get_global_for_tenant(&tenant)
                    .await
                    .map_err(|_| Code::Unavailable)?;
                if config.gateway.auth_enabled {
                    return Err(Code::Unauthorized);
                }
                None
            } else {
                let local = local_principal(&tenant, access.as_deref(), peer, &uri, &headers);
                Some(authenticate_request(tenant.clone(), &headers, local).await?)
            };
            let _slot = REQUESTS.try_acquire().map_err(|_| Code::Backpressure)?;
            let Query(query) = query.map_err(|_| Code::InvalidRequest)?;
            let directory = match (query.global, query.session_id, query.project_id) {
                (true, None, None) => None,
                (false, Some(session_id), None) => {
                    let identity = identity.as_ref().ok_or(Code::Unauthorized)?;
                    let context = identity.session(MediaSessionQuery { session_id }).await?;
                    Some(context.directory)
                }
                (false, None, Some(project_id)) => {
                    let identity = identity.as_ref().ok_or(Code::Unauthorized)?;
                    let scope =
                        ProjectScope::new(identity.tenant.clone(), ProjectId::from(project_id))
                            .map_err(|_| Code::InvalidRequest)?;
                    let directory = crate::project::get(&scope).await.map_err(|_| Code::Unavailable)?
                        .ok_or(Code::NotFound)?.worktree;
                    Some(directory)
                }
                _ => return Err(Code::InvalidRequest),
            };
            catalog_response(catalog_models(tenant, directory, query.operation).await?)
        }
        .await,
    )
}

pub(super) async fn provider_models(
    Extension(tenant): Extension<TenantScope>,
    local: Option<Extension<gateway_provider::LocalProviderCatalog>>,
    peer: Option<Extension<ConnectInfo<SocketAddr>>>,
    uri: Uri,
    headers: HeaderMap,
    query: Result<Query<MediaProviderCatalogQuery>, QueryRejection>,
) -> Response {
    respond(
        async {
            if !headers.contains_key(header::AUTHORIZATION)
                && !headers.contains_key(header::ORIGIN)
                && gateway_provider::is_local_catalog_request(&tenant, local, peer, &uri, &headers)
            {
                let config = agent_config::runtime::get_global_for_tenant(&tenant)
                    .await
                    .map_err(|_| Code::Unavailable)?;
                if config.gateway.auth_enabled {
                    return Err(Code::Unauthorized);
                }
            } else {
                authenticate_headers(tenant.clone(), &headers).await?;
            }
            let _slot = REQUESTS.try_acquire().map_err(|_| Code::Backpressure)?;
            let Query(query) = query.map_err(|_| Code::InvalidRequest)?;
            let directory = crate::gateway::instance::resolve_directory(
                &crate::gateway::instance::InstanceQuery { directory: query.directory },
                &headers,
            );
            catalog_response(catalog_models(tenant, Some(directory), query.operation).await?)
        }
        .await,
    )
}

async fn catalog_models(
    tenant: TenantScope,
    directory: Option<String>,
    operation: Option<MediaOperation>,
) -> Result<Vec<MediaModel>, Code> {
    if operation == Some(MediaOperation::ImageUnderstand) {
        return image_turn::models(tenant, directory).await;
    }
    let routes = match directory {
        Some(directory) => deployments::routes(tenant, directory, None).await?,
        None => deployments::global_routes(tenant).await?,
    };
    let mut models = BTreeMap::<_, MediaModel>::new();
    let can_extract = deployments::frame_extractor().is_some();
    for Route { model, capability, .. } in routes {
        if operation.is_some_and(|operation| !model.operations.contains(&operation)) {
            continue;
        }
        if capability == app_models::media_capabilities::MediaCapability::VideoUnderstandingFrames
            && !can_extract
        {
            continue;
        }
        let key = (model.deployment_id.clone(), model.model_id.clone());
        models
            .entry(key)
            .and_modify(|existing| {
                for operation in &model.operations {
                    if !existing.operations.contains(operation) {
                        existing.operations.push(*operation);
                    }
                }
            })
            .or_insert(model);
    }
    Ok(models.into_values().collect())
}

fn catalog_response(models: Vec<MediaModel>) -> Result<impl IntoResponse, Code> {
    let body = serde_json::to_vec(&MediaModels { models }).map_err(|_| Code::Unavailable)?;
    if body.len() > agent_gateway::api::media::MAX_MEDIA_JSON_BYTES {
        return Err(Code::Unavailable);
    }
    Ok(([(header::CONTENT_TYPE, "application/json")], body))
}

async fn submit(Extension(identity): Extension<Identity>, request: Request) -> Response {
    respond(
        async {
            let _slot = REQUESTS.try_acquire().map_err(|_| Code::Backpressure)?;
            let Json(request) =
                Json::<MediaSubmit>::from_request(request, &()).await.map_err(|error| {
                    if error.status() == StatusCode::PAYLOAD_TOO_LARGE {
                        Code::PayloadTooLarge
                    } else {
                        Code::InvalidRequest
                    }
                })?;
            let context = identity
                .session(MediaSessionQuery { session_id: request.session_id.clone() })
                .await?;
            let (request, context, files) = prepare(context, request).await?;
            let selected = (request.deployment_id.clone(), request.model_id.clone());
            let routes =
                deployments::routes(identity.tenant, context.directory.clone(), Some(selected))
                    .await?;
            let selection = deployments::select(
                routes,
                request.operation,
                !request.inputs.is_empty(),
                Some(&request.deployment_id),
                Some(&request.model_id),
            )?;
            let (status, job) = reserve(
                request, context, files, selection, tokio::runtime::Handle::current(),
            ).await?;
            Ok((status, Json(job)))
        }
        .await,
    )
}

pub(crate) struct ToolSubmission {
    pub(crate) request_id: MediaJobId,
    pub(crate) operation: MediaOperation,
    pub(crate) deployment_id: Option<String>,
    pub(crate) model_id: Option<String>,
    pub(crate) text: Option<String>,
    pub(crate) asset_ids: Vec<String>,
    pub(crate) attachment_index: Option<usize>,
}

pub(crate) async fn submit_for_tool(
    context: &crate::tools::ToolUseContext,
    mut submission: ToolSubmission,
) -> Result<MediaJob, Code> {
    if let Some(selection) = context.media_model_selection()
        && selection.operation == submission.operation
    {
        submission.deployment_id = Some(selection.deployment_id.clone());
        submission.model_id = Some(selection.model_id.clone());
    }
    submit_for_context(context, context.provider().zip(context.model()), submission).await
}

async fn submit_for_context(
    context: &crate::tools::ToolUseContext,
    preferred_model: Option<(&str, &str)>,
    submission: ToolSubmission,
) -> Result<MediaJob, Code> {
    let _slot = REQUESTS.try_acquire().map_err(|_| Code::Backpressure)?;
    let attachment = submission
        .attachment_index
        .map(|index| context.media_image_source(index).ok_or(Code::NotFound))
        .transpose()?;
    let (identity, runtime) = Identity::from_tool_context(context)?;
    let context = identity
        .session(MediaSessionQuery { session_id: context.session().into() })
        .await?;
    let request_id = submission.request_id;
    let scope = context.scope.clone();
    match blocking(move || storage()?.jobs.get(&scope, request_id)).await {
        Ok(job) if job.operation == submission.operation => return Ok(job),
        Ok(_) => return Err(Code::Conflict),
        Err(Code::NotFound) => {}
        Err(code) => return Err(code),
    }
    let selection = select_context_route(
        &identity,
        &context,
        submission.operation,
        attachment.is_some() || !submission.asset_ids.is_empty(),
        (submission.deployment_id, submission.model_id),
        preferred_model,
    )
    .await?;
    let mut inputs: Vec<_> = submission
        .asset_ids
        .into_iter()
        .map(|asset_id| MediaInput::Asset { asset_id })
        .collect();
    if let Some(source) = attachment {
        inputs.push(attached_image(&identity, &context, source).await?);
    }
    let request = MediaSubmit {
        request_id,
        session_id: context.session_id.clone(),
        operation: submission.operation,
        deployment_id: selection.0.model.deployment_id.clone(),
        model_id: selection.0.model.model_id.clone(),
        text: submission.text,
        inputs,
    };
    let (request, context, files) = prepare(context, request).await?;
    reserve(request, context, files, selection, runtime.clone()).await.map(|(_, job)| job)
}

async fn attached_image(
    identity: &Identity,
    context: &MediaContext,
    source: &str,
) -> Result<MediaInput, Code> {
    use std::path::Path;

    if source.contains("://") {
        return Err(Code::UnsupportedMedia);
    }
    let directory = Path::new(&context.directory);
    let config = crate::config::get_project_for_tenant(&identity.tenant, directory)
        .await
        .map_err(|_| Code::Unavailable)?;
    let bytes = if source.starts_with("data:") {
        agent_multimodal::materialize_image_reference(source, &config.multimodal, 1)
            .await
            .map_err(|_| Code::UnsupportedMedia)?
            .model_input_bytes
    } else {
        let path = attachment::resolve_path(identity, directory, Path::new(source)).await?;
        let bytes = attachment::read(&path).await?;
        let (_, max_mb) = config.multimodal.effective_limits();
        if bytes.len() > max_mb * 1024 * 1024 {
            return Err(Code::PayloadTooLarge);
        }
        bytes
    };
    if image::guess_format(&bytes).ok() == Some(image::ImageFormat::Bmp) {
        return blocking(move || {
            let mut reader = image::ImageReader::with_format(
                std::io::Cursor::new(bytes),
                image::ImageFormat::Bmp,
            );
            let mut limits = image::Limits::default();
            limits.max_image_width = Some(8192);
            limits.max_image_height = Some(8192);
            limits.max_alloc = Some(128 * 1024 * 1024);
            reader.limits(limits);
            let image = reader.decode().map_err(|_| Code::UnsupportedMedia)?;
            let mut png = std::io::Cursor::new(Vec::new());
            image.write_to(&mut png, image::ImageFormat::Png).map_err(|_| Code::UnsupportedMedia)?;
            MediaInput::upload("image/png".into(), png.get_ref())
        })
        .await;
    }
    MediaInput::upload(image_mime(&bytes)?.into(), &bytes)
}

async fn select_context_route(
    identity: &Identity,
    context: &MediaContext,
    operation: MediaOperation,
    has_inputs: bool,
    (mut deployment_id, mut model_id): (Option<String>, Option<String>),
    preferred_model: Option<(&str, &str)>,
) -> Result<(Route, Option<Route>), Code> {
    if deployment_id.is_none()
        && model_id.is_none()
        && let Some(default) = default_operation(operation)
    {
        let config = crate::config::get_project_for_tenant(
            &identity.tenant,
            std::path::Path::new(&context.directory),
        )
        .await
        .map_err(|_| Code::Unavailable)?;
        if let Some(model) = config.multimodal.media_models.get(&default) {
            deployment_id = Some(model.deployment_id.clone());
            model_id = Some(model.model_id.clone());
        }
    }
    let selected = deployment_id.clone().zip(model_id.clone());
    let mut routes =
        deployments::routes(identity.tenant.clone(), context.directory.clone(), selected).await?;
    if deployment_id.is_none() && model_id.is_none() {
        routes.sort_by_key(|route| {
            let selected = preferred_model.is_some_and(|(provider, model)| {
                provider == route.provider_id.as_str() && model == route.model.model_id.as_str()
            });
            (!selected, route.provider_id != deployments::SHIJU_PROVIDER_ID)
        });
    }
    let qualified = model_id.as_deref().filter(|id| {
        deployment_id.is_none()
            && !routes.iter().any(|route| {
                route.model.model_id == *id && route.model.operations.contains(&operation)
            })
    }).and_then(|id| id.split_once('/'));
    let model_id = if let Some((provider, model)) = qualified {
        routes.retain(|route| route.provider_id == provider);
        Some(model)
    } else {
        model_id.as_deref()
    };
    deployments::select(
        routes,
        operation,
        has_inputs,
        deployment_id.as_deref(),
        model_id,
    )
}

fn default_operation(operation: MediaOperation) -> Option<config_tools::MediaDefaultOperation> {
    use config_tools::MediaDefaultOperation as DefaultOperation;

    Some(match operation {
        MediaOperation::ImageGenerate => DefaultOperation::ImageGenerate,
        MediaOperation::VideoGenerate => DefaultOperation::VideoGenerate,
        MediaOperation::VideoUnderstand => DefaultOperation::VideoUnderstand,
        MediaOperation::SpeechSynthesize => DefaultOperation::SpeechSynthesize,
        MediaOperation::AudioTranscribe => DefaultOperation::AudioTranscribe,
        _ => return None,
    })
}

pub(crate) async fn jobs_for_tool(
    context: &crate::tools::ToolUseContext,
    ids: Vec<MediaJobId>,
) -> Result<Vec<Result<MediaJob, Code>>, Code> {
    let _slot = REQUESTS.try_acquire().map_err(|_| Code::Backpressure)?;
    let (identity, _) = Identity::from_tool_context(context)?;
    let scope = identity
        .session(MediaSessionQuery { session_id: context.session().into() })
        .await?
        .scope;
    blocking(move || {
        let store = storage()?;
        Ok(ids.into_iter().map(|id| store.jobs.get(&scope, id)).collect())
    })
    .await
}

async fn prepare(
    context: MediaContext,
    request: MediaSubmit,
) -> Result<(MediaSubmit, MediaContext, Vec<MediaFile>), Code> {
    blocking(move || {
        request.validate()?;
        let files = inputs(storage()?, &context, &request.inputs)?;
        validate_inputs(request.operation, request.text.as_deref(), &files)?;
        Ok((request, context, files))
    })
    .await
}

async fn reserve(
    request: MediaSubmit,
    context: MediaContext,
    files: Vec<MediaFile>,
    (route, asr): (Route, Option<Route>),
    runtime: tokio::runtime::Handle,
) -> Result<(StatusCode, MediaJob), Code> {
    let extractor = deployments::frame_extractor();
    if asr.is_some() && extractor.is_none() {
        return Err(Code::Unavailable);
    }
    blocking(move || {
        let store = storage()?;
        let worker = WORKERS.try_acquire().ok();
        match store.jobs.reserve_with_capacity(&context.scope, &request, worker.is_some())? {
            MediaReservation::Existing(job) => Ok((StatusCode::OK, job)),
            MediaReservation::Start { job, cancellation } => {
                // Workers belong to the gateway even when the caller ends its response or turn.
                let worker = worker.expect("a new job requires a worker slot");
                runtime.spawn(async move {
                    let _worker = worker;
                    execute(request, context, route, asr.zip(extractor), files, cancellation).await;
                });
                Ok((StatusCode::ACCEPTED, job))
            }
        }
    })
    .await
}

fn inputs(
    store: &Storage,
    context: &MediaContext,
    inputs: &[MediaInput],
) -> Result<Vec<MediaFile>, Code> {
    let mut files = Vec::with_capacity(inputs.len());
    let mut remaining = MAX_MEDIA_UPLOAD_BYTES;
    for input in inputs {
        let file = match input {
            MediaInput::Upload { mime, .. } => {
                let bytes = input.decode_upload()?.ok_or(Code::InvalidRequest)?;
                if mime.starts_with("image/") && image_mime(&bytes)? != mime.as_str() {
                    return Err(Code::UnsupportedMedia);
                }
                MediaFile { mime: mime.clone(), bytes }
            }
            MediaInput::Asset { asset_id } => {
                let (job, asset) = store.jobs.find_asset(&context.scope, asset_id)?;
                if asset.byte_len > remaining as u64 {
                    return Err(Code::PayloadTooLarge);
                }
                let bytes = match asset.source {
                    MediaAssetSource::Image { .. } => store.jobs.read_image(
                        &context.scope,
                        job,
                        asset_id,
                        &store.images,
                        &context.image_scope,
                    )?,
                    MediaAssetSource::Stream => {
                        let mut bytes = Vec::new();
                        std::fs::File::open(store.streams.join(&asset.id))
                            .map_err(|_| Code::NotFound)?
                            .take(asset.byte_len + 1)
                            .read_to_end(&mut bytes)
                            .map_err(|_| Code::Unavailable)?;
                        if bytes.len() as u64 != asset.byte_len {
                            return Err(Code::Unavailable);
                        }
                        bytes
                    }
                };
                MediaFile { mime: asset.mime, bytes }
            }
        };
        remaining = remaining.checked_sub(file.bytes.len()).ok_or(Code::PayloadTooLarge)?;
        files.push(file);
    }
    Ok(files)
}

fn image_mime(bytes: &[u8]) -> Result<&'static str, Code> {
    let format = image::guess_format(bytes).map_err(|_| Code::UnsupportedMedia)?;
    if !matches!(
        format,
        image::ImageFormat::Png
            | image::ImageFormat::Jpeg
            | image::ImageFormat::WebP
            | image::ImageFormat::Gif
    ) {
        return Err(Code::UnsupportedMedia);
    }
    Ok(format.to_mime_type())
}

fn validate_inputs(
    operation: MediaOperation,
    text: Option<&str>,
    files: &[MediaFile],
) -> Result<(), Code> {
    use MediaOperation::*;
    let image = |file: &MediaFile| file.mime.starts_with("image/");
    let valid = match operation {
        ImageGenerate | SpeechSynthesize => files.is_empty(),
        ImageEdit | ImageUnderstand => !files.is_empty() && files.iter().all(image),
        VideoGenerate => files.len() <= 1 && files.iter().all(image),
        AudioTranscribe => matches!(files, [file] if transcription_extension(&file.mime).is_some()),
        VideoUnderstand => matches!(files, [file] if file.mime.starts_with("video/")),
    };
    if !valid {
        return Err(Code::UnsupportedMedia);
    }
    if matches!(operation, ImageGenerate | ImageEdit | VideoGenerate | SpeechSynthesize)
        && text.is_none_or(|text| text.trim().is_empty())
    {
        return Err(Code::InvalidRequest);
    }
    Ok(())
}

async fn execute(
    request: MediaSubmit,
    context: MediaContext,
    route: Route,
    asr: Option<(Route, PathBuf)>,
    files: Vec<MediaFile>,
    cancellation: CancellationToken,
) {
    let id = request.request_id;
    let scope = context.scope.clone();
    if blocking(move || {
        let store = storage()?;
        let state = MediaJobState::Running { progress_percent: None };
        store.jobs.update(&scope, id, state).inspect_err(|_| store.jobs.abandon(&scope, id))
    })
    .await
    .is_err()
    {
        return;
    }
    let progress_scope = context.scope.clone();
    let (progress, mut updates) = tokio::sync::mpsc::channel(1);
    let progress_worker = tokio::spawn(async move {
        while let Some(value) = updates.recv().await {
            let scope = progress_scope.clone();
            let _ = blocking(move || {
                storage()?.jobs.update(
                    &scope,
                    id,
                    MediaJobState::Running { progress_percent: Some(value) },
                )
            })
            .await;
        }
    });
    let output = execute_media(request.text, files, route, asr, &cancellation, |value| {
        let _ = progress.try_send(value);
    })
    .await;
    drop(progress);
    let _ = progress_worker.await;
    let _ = blocking(move || {
        let store = storage()?;
        if cancellation.is_cancelled() {
            return Ok(());
        }
        let result = match output {
            Ok(Ok(output)) => publish(store, &context, id, output),
            Ok(Err(MediaFailure::SubmissionUnknown)) => {
                store.jobs.update(&context.scope, id, MediaJobState::SubmissionUnknown).map(|_| ())
            }
            Ok(Err(error)) => failed(store, &context, id, failure_code(error)),
            Err(code) => failed(store, &context, id, code),
        };
        result.inspect_err(|_| store.jobs.abandon(&context.scope, id))
    })
    .await;
}

async fn execute_media(
    mut text: Option<String>,
    mut files: Vec<MediaFile>,
    route: Route,
    asr: Option<(Route, PathBuf)>,
    cancellation: &CancellationToken,
    progress: impl FnMut(u8) + Send,
) -> Result<Result<MediaOutput, MediaFailure>, Code> {
    if let Some((asr, executable)) = asr {
        let video = files.pop().ok_or(Code::UnsupportedMedia)?;
        let (frames, audio) = frames::extract(&executable, video, cancellation).await?;
        files = frames;
        let prompt = text.as_deref().unwrap_or("Describe the supplied video.");
        let transcript = if let Some(audio) = audio {
            asr.endpoint
                .execute(None, vec![audio], cancellation, |_| {})
                .await
                .map_err(failure_code)?
                .text
                .ok_or(Code::UpstreamFailed)?
                .chars()
                .take(2048)
                .collect::<String>()
        } else {
            String::new()
        };
        text = Some(format!(
            "{prompt}\nUse the sampled frames and any transcript excerpt from the first 30 seconds.\nTranscript:\n{transcript}"
        ));
    }
    Ok(route.endpoint.execute(text, files, cancellation, progress).await)
}

fn failure_code(error: MediaFailure) -> Code {
    match error {
        MediaFailure::InvalidInput => Code::InvalidRequest,
        MediaFailure::Unsupported => Code::UnsupportedMedia,
        MediaFailure::TooLarge => Code::PayloadTooLarge,
        MediaFailure::Upstream | MediaFailure::SubmissionUnknown | MediaFailure::Canceled => {
            Code::UpstreamFailed
        }
    }
}

fn failed(store: &Storage, context: &MediaContext, id: MediaJobId, code: Code) -> Result<(), Code> {
    store.jobs.update(&context.scope, id, MediaJobState::Failed { code }).map(|_| ())
}

fn publish(
    store: &Storage,
    context: &MediaContext,
    id: MediaJobId,
    output: MediaOutput,
) -> Result<(), Code> {
    let mut streams = Vec::new();
    let state = (|| {
        let mut assets = Vec::new();
        for file in output.files {
            let length = file.bytes.len() as u64;
            if length == 0 || length > MAX_MEDIA_ASSET_BYTES {
                return Err(Code::PayloadTooLarge);
            }
            let asset = if file.mime.starts_with("image/") {
                let mime = image_mime(&file.bytes)?;
                let image_id = store
                    .images
                    .put(&context.image_scope, &file.bytes, mime, &file.bytes, mime)
                    .map_err(|_| Code::Unavailable)?;
                store
                    .images
                    .register_session_ref(&context.image_scope, &image_id, &context.session_id)
                    .map_err(|_| Code::Unavailable)?;
                MediaJobStore::image_descriptor(
                    &context.scope,
                    &store.images,
                    &context.image_scope,
                    &image_id,
                )?
            } else {
                let id = MediaJobId::new_v4().simple().to_string();
                let mime = if file.mime == "application/octet-stream" {
                    frames::video_mime(&file.bytes).ok_or(Code::UnsupportedMedia)?.into()
                } else {
                    file.mime
                };
                let asset = MediaAsset {
                    id,
                    mime,
                    byte_len: length,
                    width: None,
                    height: None,
                    duration_ms: None,
                    source: MediaAssetSource::Stream,
                };
                asset.validate()?;
                let mut temporary = tempfile::NamedTempFile::new_in(&store.streams)
                    .map_err(|_| Code::Unavailable)?;
                temporary.write_all(&file.bytes).map_err(|_| Code::Unavailable)?;
                temporary.as_file().sync_all().map_err(|_| Code::Unavailable)?;
                let path = store.streams.join(&asset.id);
                temporary.persist_noclobber(&path).map_err(|_| Code::Unavailable)?;
                streams.push(path);
                asset
            };
            assets.push(asset);
        }
        let result = MediaResult { text: output.text, assets };
        result.validate()?;
        store.jobs.update(&context.scope, id, MediaJobState::Succeeded { result })?;
        Ok(())
    })();
    if let Err(code) = state {
        for path in streams {
            let _ = std::fs::remove_file(path);
        }
        return failed(store, context, id, code);
    }
    Ok(())
}

async fn job(
    Extension(identity): Extension<Identity>,
    Path(id): Path<String>,
    query: Result<Query<MediaSessionQuery>, QueryRejection>,
) -> Response {
    respond(read_job(identity, id, query, false).await.map(Json))
}

async fn cancel(
    Extension(identity): Extension<Identity>,
    Path(id): Path<String>,
    query: Result<Query<MediaSessionQuery>, QueryRejection>,
) -> Response {
    respond(read_job(identity, id, query, true).await.map(Json))
}

async fn read_job(
    identity: Identity,
    id: String,
    query: Result<Query<MediaSessionQuery>, QueryRejection>,
    cancel: bool,
) -> Result<agent_gateway::api::media::MediaJob, Code> {
    let id = MediaJobId::parse_str(&id).map_err(|_| Code::NotFound)?;
    let context = identity.session(query_session(query)?).await?;
    blocking(move || {
        let store = storage()?;
        if cancel {
            store.jobs.cancel(&context.scope, id)
        } else {
            store.jobs.get(&context.scope, id)
        }
    })
    .await
}

async fn asset(
    Extension(identity): Extension<Identity>,
    Path((id, asset_id)): Path<(String, String)>,
    query: Result<Query<MediaSessionQuery>, QueryRejection>,
) -> Response {
    respond(
        async {
            let reader = READERS.try_acquire().map_err(|_| Code::Backpressure)?;
            let id = MediaJobId::parse_str(&id).map_err(|_| Code::NotFound)?;
            let context = identity.session(query_session(query)?).await?;
            let (asset, file) = blocking(move || {
                let store = storage()?;
                let asset = store.jobs.asset(&context.scope, id, &asset_id)?;
                let file = match asset.source {
                    MediaAssetSource::Image { .. } => {
                        let bytes = store.jobs.read_image(
                            &context.scope,
                            id,
                            &asset_id,
                            &store.images,
                            &context.image_scope,
                        )?;
                        AssetFile::Image(bytes)
                    }
                    MediaAssetSource::Stream => {
                        let file = std::fs::File::open(store.streams.join(&asset.id))
                            .map_err(|_| Code::NotFound)?;
                        if file.metadata().map_err(|_| Code::Unavailable)?.len() != asset.byte_len {
                            return Err(Code::Unavailable);
                        }
                        AssetFile::Stream(tokio::fs::File::from_std(file))
                    }
                };
                Ok((asset, file))
            })
            .await?;
            let body = match file {
                AssetFile::Image(bytes) => {
                    Body::from_stream(futures_util::stream::once(async move {
                        let _reader = reader;
                        Ok::<_, std::io::Error>(Bytes::from(bytes))
                    }))
                }
                AssetFile::Stream(file) => {
                    let stream = futures_util::stream::try_unfold(
                        (file, reader),
                        |(mut file, reader)| async move {
                            let mut buffer = vec![0; 64 * 1024];
                            let read = file.read(&mut buffer).await?;
                            buffer.truncate(read);
                            Ok::<_, std::io::Error>(
                                (read != 0).then_some((Bytes::from(buffer), (file, reader))),
                            )
                        },
                    );
                    let stream = bounded_media_asset_stream(&asset, stream)?
                        .map_err(|code| std::io::Error::other(code.message()));
                    Body::from_stream(stream)
                }
            };
            Ok((
                [
                    (header::CONTENT_TYPE, asset.mime),
                    (header::CONTENT_LENGTH, asset.byte_len.to_string()),
                    (header::X_CONTENT_TYPE_OPTIONS, "nosniff".into()),
                ],
                body,
            ))
        }
        .await,
    )
}

enum AssetFile {
    Image(Vec<u8>),
    Stream(tokio::fs::File),
}

use futures_util::TryStreamExt as _;

#[cfg(test)]
#[path = "media_tests.rs"]
pub(crate) mod tests;
