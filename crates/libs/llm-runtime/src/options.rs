use serde_json::Value;

pub fn merge_deep_value(target: &mut Value, source: &Value) {
    match (target, source) {
        (Value::Object(t), Value::Object(s)) => {
            for (k, sv) in s {
                match t.get_mut(k) {
                    Some(tv) => merge_deep_value(tv, sv),
                    None => {
                        t.insert(k.clone(), sv.clone());
                    }
                }
            }
        }
        (t, s) => {
            *t = s.clone();
        }
    }
}
#[cfg(test)]
#[path = "options_tests.rs"]
mod options_tests;
