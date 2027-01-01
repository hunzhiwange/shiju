use std::collections::{HashMap, HashSet};

use super::Todo;

fn status_rank(status: &str) -> u8 {
    match status {
        "completed" => 4,
        "blocked" | "cancelled" => 3,
        "in_progress" => 2,
        "pending" => 1,
        _ => 0,
    }
}

fn parse_numeric_id(id: &str) -> Option<u64> {
    let s = id.trim();
    if s.is_empty() {
        return None;
    }
    let n = s.parse::<u64>().ok()?;
    if n == 0 { None } else { Some(n) }
}

fn alloc_numeric_id(used: &mut HashSet<u64>) -> String {
    let mut n = 1u64;
    while used.contains(&n) {
        n = n.saturating_add(1);
    }
    used.insert(n);
    n.to_string()
}

pub(super) fn normalize_todos(mut todos: Vec<Todo>) -> Vec<Todo> {
    for todo in &mut todos {
        todo.content = todo.content.trim().to_string();
        todo.status = todo.status.trim().to_string();
        todo.priority = todo.priority.trim().to_string();
        todo.id = todo.id.trim().to_string();
    }

    let mut by_content: Vec<Todo> = Vec::new();
    let mut index_by_content: HashMap<String, usize> = HashMap::new();
    for todo in todos {
        let key = todo.content.clone();
        if let Some(&idx) = index_by_content.get(&key) {
            let existing = &mut by_content[idx];
            if status_rank(&todo.status) > status_rank(&existing.status) {
                existing.status = todo.status;
            }
            if existing.priority.is_empty() && !todo.priority.is_empty() {
                existing.priority = todo.priority;
            }
            continue;
        }
        index_by_content.insert(key, by_content.len());
        by_content.push(todo);
    }

    let mut used: HashSet<u64> = HashSet::new();
    for todo in &mut by_content {
        let Some(n) = parse_numeric_id(&todo.id) else {
            todo.id.clear();
            continue;
        };
        if used.contains(&n) {
            todo.id.clear();
            continue;
        }
        used.insert(n);
        todo.id = n.to_string();
    }

    for todo in &mut by_content {
        if todo.id.trim().is_empty() {
            todo.id = alloc_numeric_id(&mut used);
        }
    }

    by_content
}
