mod load;

pub use load::{is_aieos_configured, load_aieos_identity};

#[cfg(test)]
mod tests;
