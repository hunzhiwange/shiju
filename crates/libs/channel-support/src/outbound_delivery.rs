use std::fmt;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DeliveryFailureKind {
    NotSent,
    Rejected,
    Unknown,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ChannelDeliveryError {
    pub confirmed_parts: usize,
    pub total_parts: usize,
    pub failed_part_index: usize,
    pub kind: DeliveryFailureKind,
}

impl fmt::Display for ChannelDeliveryError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "channel delivery {:?}: confirmed {}/{} parts, failed part {}",
            self.kind, self.confirmed_parts, self.total_parts, self.failed_part_index
        )
    }
}

impl std::error::Error for ChannelDeliveryError {}

#[cfg(test)]
#[path = "outbound_delivery_tests.rs"]
mod tests;
