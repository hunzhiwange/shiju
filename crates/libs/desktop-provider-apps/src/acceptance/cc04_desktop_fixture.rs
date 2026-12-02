//! Loopback-only responses for the explicit Desktop native window case.
use serde_json::{Value, json};
use std::collections::BTreeMap;
pub struct Fixture {
    forms: BTreeMap<String, Value>,
}
impl Fixture {
    pub fn new() -> Self {
        Self {
            forms: BTreeMap::from([(
                "provider-0".into(),
                json!({"name":"中文供应商 0","baseUrl":"https://fixture-api.example.test","official":false,"directEditable":true}),
            )]),
        }
    }
    pub fn handle(
        &mut self,
        path: &str,
        id: &str,
        payload: &[u8],
        basics: &mut BTreeMap<String, Value>,
    ) -> Option<(&'static str, Value)> {
        if !(path.ends_with("/form/read")
            || path.ends_with("/import-claude")
            || path.ends_with("/config")
            || path.ends_with("/switch"))
        {
            return None;
        }
        let value: Value = serde_json::from_slice(payload).unwrap();
        assert_eq!(value["targetHostId"], "fixture-host");
        let mut status = "200 OK";
        let result = if path.ends_with("/form/read") {
            self.forms.get(id).cloned().unwrap_or_else(|| {
                status = "404 Not Found";
                Value::Null
            })
        } else if path.ends_with("/import-claude") {
            json!({"imported":0})
        } else if path.ends_with("/switch") {
            json!({"catalogSaved":false,"live":"applied"})
        } else {
            let profile = &value["profile"];
            let config = &profile["config"];
            if config["kind"] != "official"
                && (!config["baseUrl"].as_str().unwrap_or_default().starts_with("https://")
                    || config["authToken"].as_str().unwrap_or_default().is_empty())
            {
                status = "422 Unprocessable Entity";
                Value::Null
            } else {
                basics.insert(
                    id.into(),
                    json!({"name":profile["name"],"category":null,"notes":null,"websiteUrl":null}),
                );
                self.forms.insert(id.into(),json!({"name":profile["name"],"baseUrl":config["baseUrl"].as_str().unwrap_or_default(),"official":config["kind"]=="official","directEditable":true}));
                json!({"catalogSaved":true,"live":if value["activation"]=="catalog_only" {"not_attempted"}else{"applied"}})
            }
        };
        Some((status, result))
    }
}
