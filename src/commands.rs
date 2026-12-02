//! The console commands: `Spatie\ScheduleMonitor\Commands`.

use std::collections::HashMap;

use laravel::console::{Console, command, escape_markup};
use laravel::container::Inject;
use laravel::model::create;
use laravel::time::Timestamp;

use crate::models::MonitoredScheduledTask;
use crate::monitor::ScheduleMonitor;
use crate::tasks::{ScheduledTask, ScheduledTasks};

/// Sync the schedule of the app with the schedule monitor
#[command("schedule-monitor:sync")]
pub async fn sync(
    /// Keep the monitored tasks that are no longer in the schedule.
    #[arg(long)]
    keep_old: bool,
    monitor: Inject<ScheduleMonitor>,
    console: &mut Console,
) -> laravel::Result<()> {
    console.success("Start syncing schedule...");
    console.info("Start syncing schedule with database...");

    let tasks = ScheduledTasks::for_schedule(&monitor).await?;
    let mut ids = Vec::new();
    for task in tasks.unique_tasks() {
        let name = task.name().expect("unique tasks have a name");
        let r#type = task.r#type().map(str::to_owned);
        let cron_expression = task.cron_expression().to_owned();
        let timezone = task.timezone();
        let grace_time_in_minutes = task.grace_time_in_minutes();

        let stored = MonitoredScheduledTask::update_or_create(
            MonitoredScheduledTask::name.eq(name),
            create!(MonitoredScheduledTask {
                r#type,
                cron_expression,
                timezone,
                grace_time_in_minutes,
                ..
            }),
        )
        .await?;
        ids.push(stored.id);
    }

    if !keep_old {
        MonitoredScheduledTask::query()
            .filter(MonitoredScheduledTask::id.is_not_in(ids))
            .delete()
            .await?;
    }

    let count = MonitoredScheduledTask::query().count().await?;
    let noun = if count == 1 {
        "scheduled task"
    } else {
        "scheduled tasks"
    };
    console.line(format!("All done! Now monitoring {count} {noun}."));
    console.line("Run schedule-monitor:list to see which jobs are now monitored.");

    Ok(())
}

/// Display monitored scheduled tasks
#[command("schedule-monitor:list")]
pub async fn list(monitor: Inject<ScheduleMonitor>, console: &mut Console) -> laravel::Result<()> {
    let date_format = crate::config::current().date_format;
    let tasks = ScheduledTasks::for_schedule(&monitor).await?;
    let stored: HashMap<String, MonitoredScheduledTask> = MonitoredScheduledTask::query()
        .get()
        .await?
        .into_iter()
        .map(|task| (task.name.clone(), task))
        .collect();
    let format = |time: Option<Timestamp>| {
        time.map_or_else(
            || "--".to_owned(),
            |time| {
                time.to_zoned_datetime(laravel::time::tz::TimeZone::UTC)
                    .strftime(&date_format)
                    .to_string()
            },
        )
    };

    let unique = tasks.unique_tasks();
    let (monitored, ready): (Vec<&ScheduledTask>, Vec<&ScheduledTask>) = unique
        .into_iter()
        .partition(|task| task.name().is_some_and(|name| stored.contains_key(&name)));

    title(console, "Monitored Tasks");
    if monitored.is_empty() {
        console.line("There currently are no tasks being monitored!");
    }
    let now = laravel::now().timestamp();
    for task in monitored {
        let record = &stored[&task.name().unwrap_or_default()];
        task_line(console, task);

        let late = task.last_run_finished_too_late(record) && record.last_finished_at.is_some();
        let failed = ScheduledTask::last_run_failed(record);
        console.markup(format!(
            "  ⇁ Started at: {}   ⇁ Finished at: {}   ⇁ Failed at: {}",
            format(record.last_started_at),
            red_if(late, &format(record.last_finished_at)),
            red_if(failed, &format(record.last_failed_at)),
        ));
        console.line(format!(
            "  ⇁ Next run: {}   ⇁ Grace time: {} minutes",
            format(task.next_run_at(now)),
            task.grace_time_in_minutes(),
        ));
        if late {
            console.markup("  <fg=red>⇁ Late: the last run didn't finish on time.</>");
        }
    }

    if !ready.is_empty() {
        console.new_line();
        title(console, "Run sync to start monitoring");
        console.line("These tasks will be monitored after running: schedule-monitor:sync");
        for task in ready {
            task_line(console, task);
        }
    }

    let unnamed = tasks.unnamed_tasks();
    if !unnamed.is_empty() {
        console.new_line();
        title(console, "Unnamed Tasks");
        console.line("These tasks cannot be monitored because no name could be determined for them.");
        for task in unnamed {
            task_line(console, task);
        }
        console.line(
            "To monitor these tasks you should add a name in the schedule or a monitor_name in the task options \
             to manually specify a name.",
        );
    }

    let duplicates = tasks.duplicate_tasks();
    if !duplicates.is_empty() {
        console.new_line();
        title(console, "Duplicate Tasks");
        console.line("These tasks could not be monitored because they have a duplicate name.");
        for task in duplicates {
            task_line(console, task);
        }
        console.line(
            "To monitor these tasks you should add a monitor_name in the task options to manually specify a \
             unique name.",
        );
    }

    Ok(())
}

fn title(console: &mut Console, title: &str) {
    console.markup(format!("<fg=white;bg=blue;options=bold> {title} </>"));
}

fn task_line(console: &mut Console, task: &ScheduledTask) {
    let name = task.name().unwrap_or_else(|| task.key().to_owned());
    let label = match task.r#type() {
        Some(r#type) => format!("{} <fg=gray>({type})</>", escape_markup(&name)),
        None => escape_markup(&name),
    };
    console.markup(format!(
        "{label} <fg=gray>.....</> <fg=gray>{}</>",
        task.cron_expression()
    ));
}

fn red_if(red: bool, value: &str) -> String {
    if red {
        format!("<fg=red>{value}</>")
    } else {
        value.to_owned()
    }
}
