use wry::WebViewBuilder;

pub fn with_permission_handler<'a>(builder: WebViewBuilder<'a>) -> WebViewBuilder<'a> {
    builder.with_permission_handler(|kind| match kind {
        wry::PermissionKind::Camera | wry::PermissionKind::Microphone => {
            wry::PermissionResponse::Default
        }
        _ => wry::PermissionResponse::Deny,
    })
}
