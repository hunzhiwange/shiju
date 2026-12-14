pub use config_channel_services::email::*;

use crate::traits::ChannelConfig;

impl ChannelConfig for EmailConfig {
    fn name() -> &'static str {
        "Email"
    }

    fn desc() -> &'static str {
        "Email over IMAP/SMTP"
    }
}
