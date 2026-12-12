#[cfg(target_arch = "wasm32")]
pub mod browser;
mod models;
mod store;

pub use models::{
    AccountIdentity, AccountModelError, AccountPasswordDraft, AccountPasswordField,
    AccountPasswordInput, AccountProfile, AccountProfileDraft, LoginChallenge, LoginPoll,
    ManualSkeyInput, SecretSkey, VerifiedAccount,
};
pub use store::{AccountOrigin, AccountRepository, AccountStoreError, StoredAccount};

#[cfg(test)]
#[path = "models_tests.rs"]
mod models_tests;
