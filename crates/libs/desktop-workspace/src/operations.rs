use vw_api_file::file::FileNodeKind;

#[derive(Clone)]
pub enum Operation {
    Create { root: String, path: String, kind: FileNodeKind },
    Duplicate { root: String, path: String },
    Copy { root: String, source: String, target: String },
    Move { root: String, source: String, target: String },
    Delete { root: String, path: String, recursive: bool },
}
impl Operation {
    fn source(&self) -> &str {
        match self {
            Self::Create { path, .. }
            | Self::Duplicate { path, .. }
            | Self::Delete { path, .. } => path,
            Self::Copy { source, .. } | Self::Move { source, .. } => source,
        }
    }
}
pub struct Outcome {
    pub completed: Vec<String>,
    pub targets: Vec<(String, String)>,
    pub errors: Vec<String>,
}
pub async fn run<Execute, Pending>(operations: Vec<Operation>, mut execute: Execute) -> Outcome
where
    Execute: FnMut(Operation) -> Pending,
    Pending: std::future::Future<Output = Result<Option<String>, String>>,
{
    let mut outcome = Outcome { completed: Vec::new(), targets: Vec::new(), errors: Vec::new() };
    for operation in operations {
        let source = operation.source().to_string();
        match execute(operation).await {
            Ok(target) => {
                if let Some(target) = target {
                    outcome.targets.push((source.clone(), target));
                }
                outcome.completed.push(source);
            }
            Err(error) => outcome.errors.push(format!("{source}: {error}")),
        }
    }
    outcome
}

pub mod tasks;
