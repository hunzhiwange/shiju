#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChannelHealthState {
    Healthy,
    Unhealthy,
    Timeout,
}
