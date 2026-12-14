use std::sync::{Arc, Mutex};

struct State<T> {
    loaded: bool,
    value: Option<Arc<T>>,
}

pub struct Lazy<T> {
    f: Box<dyn Fn() -> T + Send + Sync>,
    state: Mutex<State<T>>,
}

impl<T> Lazy<T> {
    pub fn new(f: impl Fn() -> T + Send + Sync + 'static) -> Self {
        Self { f: Box::new(f), state: Mutex::new(State { loaded: false, value: None }) }
    }

    pub fn get(&self) -> Arc<T> {
        let mut state = self.state.lock().expect("lazy mutex poisoned");

        if state.loaded {
            return state.value.as_ref().expect("lazy loaded without value").clone();
        }

        state.loaded = true;

        let v = Arc::new((self.f)());

        state.value = Some(v.clone());

        v
    }

    pub fn reset(&self) {
        let mut state = self.state.lock().expect("lazy mutex poisoned");

        state.loaded = false;
        state.value = None;
    }
}
