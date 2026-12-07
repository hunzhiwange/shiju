pub fn build_usage_view(app: &crate::app::App, data: &super::data::UsageData) -> iced::Element<'static, crate::app::Message> {
    let model = crate::app::components::input_panel::usage::model_info(app);
    desktop_usage::layout::build_usage_view(&super::view_input(app, model.as_ref()), data)
        .map(super::map_message)
}
