//! In-memory MCP tasks (SEP-2663) for `hex_console_wait`.
//!
//! A client that declares the tasks extension gets a task handle at once and polls `tasks/get`,
//! so the host can background the wait and wake the session when it ends. Tasks live only in this
//! process: a restart drops them and ends their waits. A client may still poll such a task, so an
//! unknown id is answered by [`super::call::ended_wait`], not by an error.

use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use rmcp::model::{CallToolResult, CreateTaskResult, DetailedTask, Task, TaskPayload, TaskStatus};
use serde_json::Value;
use tokio_util::sync::CancellationToken;

use crate::console::error::Error;

/// How long a finished or running task stays readable: the longest wait plus a day's margin.
const RETENTION: Duration = Duration::from_hours(48);
/// How often the client is told to poll, in milliseconds.
const POLL_MS: u64 = 2_000;

struct Entry {
    task: Task,
    payload: TaskPayload,
    cancel: CancellationToken,
    expires: Instant,
}

/// The tasks of one `hex mcp` process.
#[derive(Default)]
pub(super) struct Tasks(Mutex<HashMap<String, Entry>>);

impl Tasks {
    fn map(&self) -> std::sync::MutexGuard<'_, HashMap<String, Entry>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Runs `work` as a new task and returns its handle without waiting for it.
    pub(super) fn spawn(
        self: &std::sync::Arc<Self>,
        work: impl Future<Output = Result<CallToolResult, Error>> + Send + 'static,
    ) -> CreateTaskResult {
        let id = ulid::Ulid::generate().to_string();
        let now = jiff::Timestamp::now().to_string();
        let task = Task::new(&id, TaskStatus::Working, &now, &now)
            .with_ttl_ms(u64::try_from(RETENTION.as_millis()).unwrap_or(u64::MAX))
            .with_poll_interval_ms(POLL_MS);
        let cancel = CancellationToken::new();
        {
            let mut map = self.map();
            map.retain(|_, entry| entry.expires > Instant::now());
            map.insert(
                id.clone(),
                Entry {
                    task: task.clone(),
                    payload: TaskPayload::Working,
                    cancel: cancel.clone(),
                    expires: Instant::now() + RETENTION,
                },
            );
        }
        let tasks = std::sync::Arc::clone(self);
        tokio::spawn(async move {
            let payload = tokio::select! {
                () = cancel.cancelled() => TaskPayload::Cancelled,
                outcome = work => {
                    let result = outcome.unwrap_or_else(|error| super::call::failure(&error));
                    match serde_json::to_value(result) {
                        Ok(Value::Object(result)) => TaskPayload::Completed { result },
                        _ => TaskPayload::Cancelled,
                    }
                }
            };
            tasks.finish(&id, payload);
        });
        CreateTaskResult::new(task)
    }

    /// Records the end of a task unless a cancel got there first.
    fn finish(&self, id: &str, payload: TaskPayload) {
        if let Some(entry) = self.map().get_mut(id)
            && matches!(entry.payload, TaskPayload::Working)
        {
            entry.task.status = payload.status();
            entry.task.last_updated_at = jiff::Timestamp::now().to_string();
            entry.payload = payload;
        }
    }

    /// The task `id` as it stands now; `None` when unknown or expired.
    pub(super) fn get(&self, id: &str) -> Option<DetailedTask> {
        let map = self.map();
        let entry = map.get(id).filter(|entry| entry.expires > Instant::now())?;
        Some(DetailedTask::new(entry.task.clone(), entry.payload.clone()))
    }

    /// Cancels the task `id`; `false` when unknown. A finished task stays as it ended.
    pub(super) fn cancel(&self, id: &str) -> bool {
        let Some(entry) = self.map().get(id).map(|entry| entry.cancel.clone()) else {
            return false;
        };
        entry.cancel();
        // The spawned body records Cancelled; a task already finished keeps its result.
        true
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;

    async fn settled(tasks: &Tasks, id: &str) -> DetailedTask {
        for _ in 0..200 {
            let task = tasks.get(id).expect("a known task");
            if task.status().is_terminal() {
                return task;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        panic!("task {id} never ended");
    }

    #[tokio::test]
    async fn a_task_completes_with_the_tool_result() {
        let tasks = Arc::new(Tasks::default());
        let handle = tasks.spawn(async { Ok(CallToolResult::success(vec![])) });
        assert_eq!(handle.task.status, TaskStatus::Working);
        let done = settled(&tasks, &handle.task.task_id).await;
        assert!(matches!(done.payload, TaskPayload::Completed { .. }));
    }

    #[tokio::test]
    async fn a_failed_call_completes_as_an_error_result() {
        let tasks = Arc::new(Tasks::default());
        let handle = tasks.spawn(async { Err(Error::invalid_input("bad")) });
        let TaskPayload::Completed { result } = settled(&tasks, &handle.task.task_id).await.payload
        else {
            panic!("a failed call must complete with isError");
        };
        assert_eq!(result["isError"], serde_json::json!(true));
    }

    #[tokio::test]
    async fn cancel_ends_a_running_task_and_unknown_ids_are_refused() {
        let tasks = Arc::new(Tasks::default());
        let handle = tasks.spawn(std::future::pending());
        let id = handle.task.task_id;
        assert!(tasks.cancel(&id));
        assert_eq!(settled(&tasks, &id).await.status(), TaskStatus::Cancelled);
        assert!(!tasks.cancel("nope"));
        assert!(tasks.get("nope").is_none());
    }
}
