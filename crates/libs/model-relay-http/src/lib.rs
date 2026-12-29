mod aionrs_mcp;
mod aionrs_stream;
mod server;
pub use server::{
    BODY_LIMIT as REQUEST_BODY_LIMIT, RelayBackend, RelayHost, RelayRequest, RelayServer,
};

#[cfg(test)]
mod host_migration_46_tests;

#[cfg(test)]
mod host_migration_47_tests;

#[cfg(any(test, feature = "test-support"))]
pub mod relay_test_support;

pub use server::stakpak_windows::StakpakStdioRelay;
