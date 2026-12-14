use std::sync::Mutex;

pub(crate) fn global_env_lock() -> &'static Mutex<()> {
    static LOCK: Mutex<()> = Mutex::new(());
    &LOCK
}
