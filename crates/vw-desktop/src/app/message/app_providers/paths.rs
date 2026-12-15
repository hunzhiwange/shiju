pub use desktop_provider_apps::message::paths::Event;
use crate::app::{App,Message};
use desktop_provider_apps::Scope;
use iced::Task;
pub fn update(app:&mut App,event:Event)->Task<Message>{
 let current=app.app_providers.scope.as_ref().ok_or_else(||desktop_i18n::I18n::new(app.general_settings.desktop_locale).__("无法连接网关").to_string()).and_then(|s|super::list::current(app,s.app));
 let generation=app.apps_catalog.generation;
 super::provider_update::run(app,|state,token,_|desktop_provider_apps::message::paths::update(state,current,token,generation,event))
}
use desktop_settings_apps::system_settings_apps::local;
use vw_gateway_client::GatewayClient;
async fn pick_local(
    client: GatewayClient,
    scope: Scope,
) -> Result<Option<String>, ()> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let home = tokio::task::spawn_blocking(move || {
            local::local_home(&client, &scope.host).ok_or(())
        })
        .await
        .map_err(|_| ())??;
        let selected = rfd::AsyncFileDialog::new().set_directory(home).pick_folder().await;
        selected.map(|file| file.path().to_str().map(str::to_owned).ok_or(())).transpose()
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = (client, scope);
        Err(())
    }
}

pub fn message(event:Event)->Message {super::list::message(super::list::ListMessage::Paths(event))}

pub fn pick(client:GatewayClient,scope:Scope,generation:u64,catalog_generation:u64)->Task<Message>{
 Task::perform(pick_local(client,scope.clone()),move |result|message(Event::Picked{scope:scope.clone(),generation,catalog_generation,result}))
}
pub fn open(client:GatewayClient,scope:Scope,path:String)->Task<Message>{
 Task::perform(async move {
     local::local_home(&client, &scope.host).ok_or(())?;
     desktop_config::config_file_manager::open_gateway_path(client.endpoint(), &path, gateway_desktop_settings::FileManagerAction::OpenHomeDirectory).await.map_err(|_| ())
 }, |result| if result.is_ok() { Message::None } else { message(Event::FolderFailed) })
}
