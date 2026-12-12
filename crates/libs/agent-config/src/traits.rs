pub trait ChannelConfig {
    fn name() -> &'static str;
    fn desc() -> &'static str;
}

pub trait ConfigHandle {
    fn name(&self) -> &'static str;
    fn desc(&self) -> &'static str;
}
