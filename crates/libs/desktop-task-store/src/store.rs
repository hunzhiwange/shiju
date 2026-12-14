mod artifacts;
mod operations;
mod paths;
mod persistence;

pub use artifacts::{
    save_task_execution_result_artifact, write_task_execution_result_log,
};
pub use operations::{
    create_task, load_tasks_by_status, rebuild_failed_task_from_current_branch,
    reorder_tasks_in_status, update_task,
};
pub use persistence::{
    delete_task_file, load_all_tasks, load_index, load_task, rebuild_index_from_task_files,
    save_index, save_task,
};

#[cfg(test)]
#[path = "store_tests.rs"]
mod store_tests;
