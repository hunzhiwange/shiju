use axum::Json;
use axum::extract::Path;
use axum::extract::Query;
use axum::http::HeaderMap;
use vw_api_session::session::GatewaySessionMessageListQuery;

use crate::message_host::MessageHost;

use gateway_types::ApiError;
use gateway_instance::host::InstanceQuery;

use session_engine::message;

pub async fn session_message_list<H: MessageHost>(
    Path(session_id): Path<String>,
    Query(query): Query<GatewaySessionMessageListQuery>,
    headers: HeaderMap,
) -> Result<Json<Vec<message::WithParts>>, ApiError> {
    let dir = H::resolve_directory(&InstanceQuery { directory: query.directory }, &headers);
    let result =
        H::with_tenant_instance(H::current_tenant_scope(), dir, move || {
            Box::pin(async move {
                message::messages(&session_id, query.limit)
                    .await
                    .map_err(|e| ApiError::bad_request(e.to_string()))
            })
        })
        .await?;
    Ok(Json(result))
}

pub async fn session_message_get<H: MessageHost>(
    Path((session_id, message_id)): Path<(String, String)>,
    Query(query): Query<InstanceQuery>,
    headers: HeaderMap,
) -> Result<Json<message::WithParts>, ApiError> {
    let dir = H::resolve_directory(&query, &headers);
    let result =
        H::with_tenant_instance(H::current_tenant_scope(), dir, move || {
            Box::pin(async move {
                message::get(&session_id, &message_id)
                    .await
                    .map_err(|e| ApiError::bad_request(e.to_string()))
            })
        })
        .await?;
    Ok(Json(result))
}

pub async fn session_message_part_delete<H: MessageHost>(
    Path((session_id, message_id, part_id)): Path<(String, String, String)>,
    Query(query): Query<InstanceQuery>,
    headers: HeaderMap,
) -> Result<Json<bool>, ApiError> {
    let dir = H::resolve_directory(&query, &headers);
    H::with_tenant_instance(H::current_tenant_scope(), dir, move || {
        Box::pin(async move {
            let _history = message::lock_history(&session_id).await;
            message::remove_part(&session_id, &message_id, &part_id)
                .await
                .map_err(|e| ApiError::bad_request(e.to_string()))?;
            Ok(())
        })
    })
    .await?;
    Ok(Json(true))
}

pub async fn session_message_part_patch<H: MessageHost>(
    Path((session_id, message_id, part_id)): Path<(String, String, String)>,
    Query(query): Query<InstanceQuery>,
    headers: HeaderMap,
    Json(part): Json<message::Part>,
) -> Result<Json<message::Part>, ApiError> {
    if part.id() != part_id || part.message_id() != message_id || part.session_id() != session_id {
        return Err(ApiError::bad_request(format!(
            "part mismatch: path session_id='{}' message_id='{}' part_id='{}'",
            session_id, message_id, part_id
        )));
    }

    let dir = H::resolve_directory(&query, &headers);
    let saved =
        H::with_tenant_instance(H::current_tenant_scope(), dir, move || {
            Box::pin(async move {
                let _history = message::lock_history(&session_id).await;
                message::update_part(&part)
                    .await
                    .map_err(|e| ApiError::bad_request(e.to_string()))?;
                Ok(part)
            })
        })
        .await?;
    Ok(Json(saved))
}
