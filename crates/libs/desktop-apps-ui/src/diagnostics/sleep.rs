pub(crate) async fn sleep(duration: std::time::Duration) {
    #[cfg(target_arch = "wasm32")]
    {
        use wasm_bindgen::{JsCast, JsValue, closure::Closure};

        let millis = duration.as_millis().min(i32::MAX as u128) as i32;

        let Some(window) = web_sys::window() else {
            return;
        };

        let promise = js_sys::Promise::new(&mut |resolve, _reject| {
            let Ok(resolve) = resolve.dyn_into::<js_sys::Function>() else {
                return;
            };

            let cb = Closure::once(move || {
                let _ = resolve.call0(&JsValue::NULL);
            });

            let _ = window.set_timeout_with_callback_and_timeout_and_arguments_0(
                cb.as_ref().unchecked_ref(),
                millis,
            );

            cb.forget();
        });

        let _ = wasm_bindgen_futures::JsFuture::from(promise).await;
    }

    #[cfg(not(target_arch = "wasm32"))]
    {
        tokio::time::sleep(duration).await;
    }
}
