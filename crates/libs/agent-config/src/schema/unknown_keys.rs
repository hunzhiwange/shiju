use config_aggregate::Config;
use serde_json::{Map, Value};
use std::sync::OnceLock;

const MAX_SCHEMA_DEPTH: usize = 32;

static CONFIG_SCHEMA: OnceLock<Value> = OnceLock::new();

pub(crate) fn toml_value_to_json(value: toml::Value) -> Value {
    match value {
        toml::Value::String(text) => Value::String(text),
        toml::Value::Integer(number) => Value::Number(number.into()),
        toml::Value::Float(number) => {
            serde_json::Number::from_f64(number).map(Value::Number).unwrap_or(Value::Null)
        }
        toml::Value::Boolean(flag) => Value::Bool(flag),
        toml::Value::Datetime(datetime) => Value::String(datetime.to_string()),
        toml::Value::Array(items) => {
            Value::Array(items.into_iter().map(toml_value_to_json).collect())
        }
        toml::Value::Table(table) => Value::Object(
            table.into_iter().map(|(key, item)| (key, toml_value_to_json(item))).collect(),
        ),
    }
}

pub(crate) fn collect_unknown_config_keys(payload: &Value) -> Vec<String> {
    let root = config_schema();
    let mut ignored = Vec::new();
    collect_value_unknown_keys(root, root, payload, "", 0, &mut ignored);
    ignored
}

fn config_schema() -> &'static Value {
    CONFIG_SCHEMA.get_or_init(|| {
        let mut root = schemars::schema_for!(Config).to_value();
        patch_serde_aliases_and_legacy_fields(&mut root);
        root
    })
}

fn insert_property_alias(schema: &mut Map<String, Value>, target: &str, alias: &str) {
    let Some(properties) = schema.get_mut("properties").and_then(Value::as_object_mut) else {
        return;
    };
    if let Some(target_schema) = properties.get(target).cloned() {
        properties.entry(alias.to_string()).or_insert(target_schema);
    }
}

fn patch_serde_aliases_and_legacy_fields(root: &mut Value) {
    let Some(root_obj) = root.as_object_mut() else {
        return;
    };

    // Keep Config top-level #[serde(alias = ...)] keys aligned with serde deserialization.
    insert_property_alias(root_obj, "default_provider", "model_provider");
    insert_property_alias(root_obj, "default_model", "model");

    for defs_key in ["$defs", "definitions"] {
        let Some(defs) = root_obj.get_mut(defs_key).and_then(Value::as_object_mut) else {
            continue;
        };

        if let Some(agent_def) =
            defs.get_mut("AgentDefinitionConfig").and_then(Value::as_object_mut)
        {
            insert_property_alias(agent_def, "system_prompt", "prompt");
            insert_property_alias(agent_def, "allowed_tools", "tools");
            insert_property_alias(agent_def, "allowed_skills", "skills");
        }

        if let Some(email_cfg) = defs.get_mut("EmailConfig").and_then(Value::as_object_mut) {
            insert_property_alias(email_cfg, "idle_timeout_secs", "poll_interval_secs");
        }

        // StoredComputerControlUser explicitly accepts and discards these retired fields via #[serde(from = ...)].
        if let Some(user_cfg) =
            defs.get_mut("ComputerControlUserConfig").and_then(Value::as_object_mut)
            && let Some(properties) = user_cfg.get_mut("properties").and_then(Value::as_object_mut)
        {
            for legacy_field in [
                "chrome",
                "browser_permissions",
                "excel",
                "word",
                "chrome_origins",
                "excel_documents",
                "word_documents",
            ] {
                properties.entry(legacy_field.to_string()).or_insert(Value::Bool(true));
            }
        }
    }
}

fn join_path(prefix: &str, segment: &str) -> String {
    if prefix.is_empty() { segment.to_string() } else { format!("{prefix}.{segment}") }
}

fn resolve_ref<'a>(root: &'a Value, ref_str: &str) -> Option<&'a Value> {
    let pointer = ref_str.strip_prefix('#')?;
    if pointer.is_empty() {
        return Some(root);
    }
    let mut current = root;
    for raw_segment in pointer.trim_start_matches('/').split('/') {
        let segment = raw_segment.replace("~1", "/").replace("~0", "~");
        current = current.get(segment.as_str())?;
    }
    Some(current)
}

fn deref_schema<'a>(root: &'a Value, mut schema: &'a Value, depth: usize) -> &'a Value {
    let mut hops = depth;
    while hops < MAX_SCHEMA_DEPTH {
        let Some(obj) = schema.as_object() else {
            break;
        };
        let Some(ref_str) = obj.get("$ref").and_then(Value::as_str) else {
            break;
        };
        let Some(target) = resolve_ref(root, ref_str) else {
            break;
        };
        schema = target;
        hops += 1;
    }
    schema
}

fn is_open_schema(root: &Value, schema: &Value, depth: usize) -> bool {
    if depth >= MAX_SCHEMA_DEPTH {
        return true;
    }
    match schema {
        Value::Bool(true) => true,
        Value::Bool(false) => false,
        Value::Object(obj) => {
            if let Some(ref_str) = obj.get("$ref").and_then(Value::as_str)
                && let Some(target) = resolve_ref(root, ref_str)
            {
                return is_open_schema(root, target, depth + 1);
            }
            !obj.contains_key("properties")
                && !obj.contains_key("additionalProperties")
                && !obj.contains_key("oneOf")
                && !obj.contains_key("anyOf")
                && !obj.contains_key("allOf")
                && !obj.contains_key("const")
                && !obj.contains_key("enum")
                && matches!(obj.get("type"), None | Some(Value::String(_)) | Some(Value::Array(_)))
                && obj.get("type").is_none_or(|ty| match ty {
                    Value::String(name) => name == "object",
                    Value::Array(names) => names.iter().any(|item| item.as_str() == Some("object")),
                    _ => false,
                })
        }
        _ => false,
    }
}

fn is_object_compatible_schema(root: &Value, schema: &Value, depth: usize) -> bool {
    if depth >= MAX_SCHEMA_DEPTH {
        return false;
    }
    match schema {
        Value::Bool(flag) => *flag,
        Value::Object(obj) => {
            if let Some(ref_str) = obj.get("$ref").and_then(Value::as_str)
                && let Some(target) = resolve_ref(root, ref_str)
            {
                return is_object_compatible_schema(root, target, depth + 1);
            }
            if let Some(ty) = obj.get("type") {
                return match ty {
                    Value::String(name) => name == "object",
                    Value::Array(names) => names.iter().any(|item| item.as_str() == Some("object")),
                    _ => false,
                };
            }
            if obj.contains_key("properties") || obj.contains_key("additionalProperties") {
                return true;
            }
            for combinator in ["anyOf", "oneOf", "allOf"] {
                if let Some(branches) = obj.get(combinator).and_then(Value::as_array) {
                    return branches
                        .iter()
                        .any(|branch| is_object_compatible_schema(root, branch, depth + 1));
                }
            }
            if let Some(const_val) = obj.get("const") {
                return const_val.is_object();
            }
            if let Some(enum_vals) = obj.get("enum").and_then(Value::as_array) {
                return enum_vals.iter().any(Value::is_object);
            }
            true
        }
        _ => false,
    }
}

fn branch_matches_discriminator(
    root: &Value,
    branch: &Value,
    object: &Map<String, Value>,
    depth: usize,
) -> Option<bool> {
    let resolved = deref_schema(root, branch, depth);
    let properties = resolved.as_object()?.get("properties")?.as_object()?;

    let mut saw_discriminator = false;
    for (prop_name, prop_schema) in properties {
        let resolved_prop = deref_schema(root, prop_schema, depth + 1);
        let Some(prop_obj) = resolved_prop.as_object() else {
            continue;
        };
        let expected = prop_obj.get("const").or_else(|| {
            prop_obj
                .get("enum")
                .and_then(Value::as_array)
                .filter(|values| values.len() == 1)
                .and_then(|values| values.first())
        });
        if let Some(expected_value) = expected {
            saw_discriminator = true;
            if object.get(prop_name) != Some(expected_value) {
                return Some(false);
            }
        }
    }

    saw_discriminator.then_some(true)
}

fn extract_array_item_schema<'a>(
    root: &'a Value,
    schema: &'a Value,
    depth: usize,
) -> Option<&'a Value> {
    if depth >= MAX_SCHEMA_DEPTH {
        return None;
    }
    let obj = schema.as_object()?;
    if let Some(items) = obj.get("items") {
        return Some(items);
    }
    if let Some(ref_str) = obj.get("$ref").and_then(Value::as_str)
        && let Some(target) = resolve_ref(root, ref_str)
    {
        return extract_array_item_schema(root, target, depth + 1);
    }
    for combinator in ["anyOf", "oneOf", "allOf"] {
        if let Some(branches) = obj.get(combinator).and_then(Value::as_array) {
            for branch in branches {
                if let Some(items) = extract_array_item_schema(root, branch, depth + 1) {
                    return Some(items);
                }
            }
        }
    }
    None
}

fn collect_value_unknown_keys(
    root: &Value,
    schema: &Value,
    value: &Value,
    prefix: &str,
    depth: usize,
    ignored: &mut Vec<String>,
) {
    if depth >= MAX_SCHEMA_DEPTH {
        return;
    }

    match value {
        Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) => {}
        Value::Array(items) => {
            let Some(item_schema) = extract_array_item_schema(root, schema, depth) else {
                return;
            };
            if is_open_schema(root, item_schema, depth + 1) {
                return;
            }
            for (index, item) in items.iter().enumerate() {
                let path = join_path(prefix, &index.to_string());
                collect_value_unknown_keys(root, item_schema, item, &path, depth + 1, ignored);
            }
        }
        Value::Object(map) => {
            collect_object_unknown_keys(root, schema, map, prefix, depth, ignored);
        }
    }
}

fn collect_object_unknown_keys(
    root: &Value,
    schema: &Value,
    map: &Map<String, Value>,
    prefix: &str,
    depth: usize,
    ignored: &mut Vec<String>,
) {
    if depth >= MAX_SCHEMA_DEPTH || schema.as_bool() == Some(true) {
        return;
    }
    let Some(schema_obj) = schema.as_object() else {
        return;
    };

    if let Some(ref_str) = schema_obj.get("$ref").and_then(Value::as_str)
        && !schema_obj.contains_key("properties")
        && !schema_obj.contains_key("additionalProperties")
        && !schema_obj.contains_key("oneOf")
        && !schema_obj.contains_key("anyOf")
        && !schema_obj.contains_key("allOf")
    {
        if let Some(target) = resolve_ref(root, ref_str) {
            collect_object_unknown_keys(root, target, map, prefix, depth + 1, ignored);
        }
        return;
    }

    if let Some(variants) =
        schema_obj.get("oneOf").or_else(|| schema_obj.get("anyOf")).and_then(Value::as_array)
    {
        let object_variants: Vec<&Value> = variants
            .iter()
            .filter(|branch| is_object_compatible_schema(root, branch, depth + 1))
            .collect();
        if object_variants.is_empty()
            || object_variants.iter().any(|branch| is_open_schema(root, branch, depth + 1))
        {
            return;
        }
        if object_variants.len() == 1 {
            collect_object_unknown_keys(root, object_variants[0], map, prefix, depth + 1, ignored);
            return;
        }
        if let Some(matched) = object_variants
            .iter()
            .copied()
            .find(|branch| branch_matches_discriminator(root, branch, map, depth + 1) == Some(true))
        {
            collect_object_unknown_keys(root, matched, map, prefix, depth + 1, ignored);
            return;
        }
        let mut best_ignored: Option<Vec<String>> = None;
        for branch in object_variants {
            let mut candidate = Vec::new();
            collect_object_unknown_keys(root, branch, map, prefix, depth + 1, &mut candidate);
            if candidate.is_empty() {
                return;
            }
            if best_ignored.as_ref().is_none_or(|best| candidate.len() < best.len()) {
                best_ignored = Some(candidate);
            }
        }
        if let Some(best) = best_ignored {
            ignored.extend(best);
        }
        return;
    }

    if let Some(branches) = schema_obj.get("allOf").and_then(Value::as_array) {
        for (key, item_value) in map {
            let mut matched_property = false;
            let mut allow_additional_schema: Option<&Value> = None;
            let mut open = false;
            for branch in branches {
                let resolved = deref_schema(root, branch, depth + 1);
                if is_open_schema(root, resolved, depth + 1) {
                    open = true;
                    break;
                }
                let Some(branch_obj) = resolved.as_object() else {
                    continue;
                };
                if let Some(prop_schema) =
                    branch_obj.get("properties").and_then(Value::as_object).and_then(|p| p.get(key))
                {
                    matched_property = true;
                    let path = join_path(prefix, key);
                    collect_value_unknown_keys(
                        root,
                        prop_schema,
                        item_value,
                        &path,
                        depth + 1,
                        ignored,
                    );
                } else if let Some(add) = branch_obj.get("additionalProperties") {
                    if add.as_bool() == Some(true) {
                        open = true;
                        break;
                    }
                    if add.is_object() {
                        allow_additional_schema = Some(add);
                    }
                }
            }
            if open || matched_property {
                continue;
            }
            if let Some(add_schema) = allow_additional_schema {
                let path = join_path(prefix, key);
                collect_value_unknown_keys(root, add_schema, item_value, &path, depth + 1, ignored);
            } else {
                ignored.push(join_path(prefix, key));
            }
        }
        return;
    }

    let properties = schema_obj.get("properties").and_then(Value::as_object);
    let additional = schema_obj.get("additionalProperties");

    match (properties, additional) {
        (None, None) => {}
        (Some(props), additional) => {
            for (key, item_value) in map {
                if let Some(prop_schema) = props.get(key) {
                    let path = join_path(prefix, key);
                    collect_value_unknown_keys(
                        root,
                        prop_schema,
                        item_value,
                        &path,
                        depth + 1,
                        ignored,
                    );
                } else {
                    match additional {
                        Some(Value::Bool(true)) => {}
                        Some(add_schema) if add_schema.is_object() => {
                            let path = join_path(prefix, key);
                            collect_value_unknown_keys(
                                root,
                                add_schema,
                                item_value,
                                &path,
                                depth + 1,
                                ignored,
                            );
                        }
                        None | Some(Value::Bool(false)) | Some(_) => {
                            ignored.push(join_path(prefix, key));
                        }
                    }
                }
            }
        }
        (None, Some(add_schema)) => match add_schema {
            Value::Bool(true) => {}
            Value::Bool(false) => {
                for key in map.keys() {
                    ignored.push(join_path(prefix, key));
                }
            }
            Value::Object(_) => {
                for (key, item_value) in map {
                    let path = join_path(prefix, key);
                    collect_value_unknown_keys(
                        root,
                        add_schema,
                        item_value,
                        &path,
                        depth + 1,
                        ignored,
                    );
                }
            }
            _ => {}
        },
    }
}
