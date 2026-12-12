use crate::tools::view_fixture::TestApp;
fn card(app: &TestApp) -> crate::card_input::CardInput<'_> {
    app.files().card
}
mod advanced;
mod bash;
mod command;
mod header;
mod patch;
