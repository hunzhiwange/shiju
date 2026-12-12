mod execution_tests;
mod execution_results_tests;
#[cfg(not(target_arch = "wasm32"))]
mod panel_fixture;
#[cfg(not(target_arch = "wasm32"))]
mod panel_ui_tests;
#[cfg(not(target_arch = "wasm32"))]
mod forms_ui_tests;
