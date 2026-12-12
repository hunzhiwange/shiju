#[derive(Clone, Copy)]
pub enum LogoutSelection<'a> {
    Account(&'a str),
    Default,
    All,
}
