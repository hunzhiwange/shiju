use super::*;
use vw_api_app_provider_base::create::AppProviderCreate;

#[allow(clippy::too_many_arguments)]
pub async fn create(
    Extension(tenant): Extension<TenantScope>,
    database: Option<Extension<GlobalDatabase>>,
    Path((app, id)): Path<(AppId, String)>,
    policy: Option<Extension<super::claude::Policy>>,
    headers: axum::http::HeaderMap,
    _: axum::extract::Query<crate::ProviderWriteQuery>,
    body: Result<
        Json<vw_api_app_provider_base::claude::ClaudeOr<AppProviderCreate>>,
        JsonRejection,
    >,
) -> Response {
    let Ok(Json(request)) = body else {
        return error("invalid input");
    };
    let request = match request {
        vw_api_app_provider_base::claude::ClaudeOr::Claude(request) => {
            if app != AppId::Claude {
                return StatusCode::BAD_REQUEST.into_response();
            }
            return super::claude::write(
                tenant,
                database,
                headers,
                policy,
                id,
                request,
                super::claude::WriteKind::Create,
            )
            .await;
        }
        vw_api_app_provider_base::claude::ClaudeOr::Legacy(request) => request,
    };
    match tokio::task::spawn_blocking(move || store(database)?.create(&tenant, app, &id, &request))
        .await
    {
        Ok(Ok(summary)) => (StatusCode::CREATED, Json(summary)).into_response(),
        Ok(Err(message)) => error(&message),
        Err(_) => error("application provider storage unavailable"),
    }
}
