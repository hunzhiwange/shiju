use std::future::Future;
use std::net::SocketAddr;

use axum::Router;
use gateway_types::ApiError;
use gateway_types::ServeOptions;

pub async fn serve(opts: ServeOptions, router: Router) -> Result<SocketAddr, ApiError> {
    serve_until(opts, router, shutdown_signal()).await
}

pub async fn serve_until<F>(
    opts: ServeOptions,
    router: Router,
    shutdown: F,
) -> Result<SocketAddr, ApiError>
where
    F: Future<Output = ()> + Send + 'static,
{
    let (addr, handle) = start_until(opts, router, shutdown).await?;
    let res = handle.await.map_err(|e| ApiError::internal(e.to_string()))?;
    res?;
    Ok(addr)
}

pub async fn start(
    opts: ServeOptions,
    router: Router,
) -> Result<(SocketAddr, tokio::task::JoinHandle<Result<(), ApiError>>), ApiError> {
    start_until(opts, router, shutdown_signal()).await
}

pub async fn start_until<F>(
    opts: ServeOptions,
    router: Router,
    shutdown: F,
) -> Result<(SocketAddr, tokio::task::JoinHandle<Result<(), ApiError>>), ApiError>
where
    F: Future<Output = ()> + Send + 'static,
{
    let listener = bind_prefer(&opts.hostname, opts.port).await?;
    let addr = listener.local_addr().map_err(|e| ApiError::internal(e.to_string()))?;
    let handle = tokio::spawn(async move {
        use axum::serve::ListenerExt as _;

        let listener = listener.tap_io(|tcp_stream| {
            let _ = tcp_stream.set_nodelay(true);
        });
        axum::serve(listener, router.into_make_service_with_connect_info::<SocketAddr>())
            .with_graceful_shutdown(shutdown)
            .await
            .map_err(|e| ApiError::internal(e.to_string()))
    });
    Ok((addr, handle))
}

async fn shutdown_signal() {
    let _ = tokio::signal::ctrl_c().await;
}

pub async fn bind_prefer(host: &str, port: u16) -> Result<tokio::net::TcpListener, ApiError> {
    if port != 0 {
        return tokio::net::TcpListener::bind((host, port))
            .await
            .map_err(|e| ApiError::internal(e.to_string()));
    }
    if let Ok(listener) = tokio::net::TcpListener::bind((host, 4099)).await {
        return Ok(listener);
    }
    tokio::net::TcpListener::bind((host, 0)).await.map_err(|e| ApiError::internal(e.to_string()))
}
