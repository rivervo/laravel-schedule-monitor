//! The listeners that log each monitored task's lifecycle: `ScheduledTaskEventSubscriber` and
//! the `mark*` methods of `MonitoredScheduledTask`.

use laravel::container::Inject;
use laravel::event::{Event, listener};
use laravel::schedule::events::{
    ScheduledTaskFailed, ScheduledTaskFinished, ScheduledTaskSkipped, ScheduledTaskStarting,
};
use laravel::schedule::{TaskInfo, TaskResult};
use laravel::time::Timestamp;
use serde_json::{Value as Json, json};

use crate::models::{LogItemType, MonitoredScheduledTask};
use crate::monitor::{ScheduleMonitor, TaskOptions};
use crate::tasks::event_keys;

/// The monitored task of a scheduler event and its options: `findForTask`.
async fn find_for_task(
    monitor: &ScheduleMonitor,
    info: &TaskInfo,
) -> laravel::Result<Option<(MonitoredScheduledTask, TaskOptions)>> {
    for key in event_keys(info) {
        let options = monitor.options(&key);
        if options.do_not_monitor == Some(true) {
            return Ok(None);
        }
        let name: String = options.monitor_name.clone().unwrap_or(key).chars().take(255).collect();
        if let Some(task) = MonitoredScheduledTask::find_by_name(&name).await? {
            return Ok(Some((task, options)));
        }
    }

    Ok(None)
}

/// Logs the start: `markAsStarting`.
#[listener]
pub async fn mark_as_starting(
    event: Event<ScheduledTaskStarting>,
    monitor: Inject<ScheduleMonitor>,
) -> laravel::Result<()> {
    let Some((mut task, _)) = find_for_task(&monitor, &event.task).await? else {
        return Ok(());
    };

    task.create_log_item(LogItemType::Starting, Some(json!({ "memory": memory() })))
        .await?;
    let now: Timestamp = laravel::now().timestamp();
    task.update().last_started_at(now).await?;

    Ok(())
}

/// Logs a run that ended without an error: `markAsFinished`. A failed run is logged by
/// [`mark_as_failed`], since the scheduler dispatches `ScheduledTaskFailed` right after.
#[listener]
pub async fn mark_as_finished(
    event: Event<ScheduledTaskFinished>,
    monitor: Inject<ScheduleMonitor>,
) -> laravel::Result<()> {
    let result = &event.result;
    if result.error.is_some() {
        return Ok(());
    }
    let Some((mut task, options)) = find_for_task(&monitor, &result.task).await? else {
        return Ok(());
    };

    let meta = run_meta(result, &options).await;
    task.create_log_item(LogItemType::Finished, Some(meta)).await?;
    let now: Timestamp = laravel::now().timestamp();
    task.update().last_finished_at(now).await?;

    Ok(())
}

/// Logs a failure: `markAsFailed`. A run that exited with a nonzero code gets the runtime, exit
/// code, memory, and output, as a failed `ScheduledTaskFinished` does in PHP. Any other failure
/// gets its message, cut to 255 characters.
#[listener]
pub async fn mark_as_failed(
    event: Event<ScheduledTaskFailed>,
    monitor: Inject<ScheduleMonitor>,
) -> laravel::Result<()> {
    let result = &event.result;
    let Some((mut task, options)) = find_for_task(&monitor, &result.task).await? else {
        return Ok(());
    };

    let meta = if result.exit_code.is_some_and(|code| code != 0) {
        run_meta(result, &options).await
    } else {
        let message = result.error.as_ref().map(ToString::to_string).unwrap_or_default();
        json!({ "failure_message": limit(&message, 255) })
    };
    task.create_log_item(LogItemType::Failed, Some(meta)).await?;
    let now: Timestamp = laravel::now().timestamp();
    task.update().last_failed_at(now).await?;

    Ok(())
}

/// Logs a skip: `markAsSkipped`.
#[listener]
pub async fn mark_as_skipped(
    event: Event<ScheduledTaskSkipped>,
    monitor: Inject<ScheduleMonitor>,
) -> laravel::Result<()> {
    let Some((mut task, _)) = find_for_task(&monitor, &event.task).await? else {
        return Ok(());
    };

    task.create_log_item(LogItemType::Skipped, None).await?;
    let now: Timestamp = laravel::now().timestamp();
    task.update().last_skipped_at(now).await?;

    Ok(())
}

async fn run_meta(result: &TaskResult, options: &TaskOptions) -> Json {
    let runtime = (result.duration.as_secs_f64() * 100.0).round() / 100.0;
    let output = if options.store_output_in_db == Some(true) {
        match &result.output {
            Some(output) => output.text().await.ok().filter(|text| !text.is_empty()),
            None => None,
        }
    } else {
        None
    };

    json!({
        "runtime": runtime,
        "exit_code": result.exit_code,
        "memory": memory(),
        "output": output,
    })
}

/// `Str::limit($value, $limit)`: the first `limit` characters and `...` when the value is longer.
fn limit(value: &str, limit: usize) -> String {
    if value.chars().count() <= limit {
        return value.to_owned();
    }

    let mut cut: String = value.chars().take(limit).collect();
    cut.truncate(cut.trim_end().len());
    cut.push_str("...");
    cut
}

/// The resident memory of the process in bytes, for PHP's `memory_get_usage(true)`: `VmRSS` of
/// `/proc/self/status` on Linux, `None` elsewhere.
fn memory() -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let line = status.lines().find(|line| line.starts_with("VmRSS:"))?;
    let kilobytes: u64 = line.split_whitespace().nth(1)?.parse().ok()?;

    Some(kilobytes * 1024)
}
