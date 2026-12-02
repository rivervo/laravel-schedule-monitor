use std::path::PathBuf;
use std::sync::OnceLock;

use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::time::{Dates, Timestamp, ToSpan};
use laravel_schedule_monitor::{
    MonitoredScheduledTask, MonitoredScheduledTaskLogItem, ScheduleMonitorConfig, ScheduleMonitorServiceProvider,
    TaskOptions,
};
use serde_json::json;

/// The JSON `schedule:list --json` prints for the schedule of `create`.
const SCHEDULE: &str = r#"[
  {"expression":"* * * * *","command":"app emails:send '--force'","description":null,"environments":[]},
  {"expression":"0 * * * *","command":"succeeds","description":"succeeds","environments":[]},
  {"expression":"0 * * * *","command":"fails","description":"fails","environments":[]},
  {"expression":"0 * * * *","command":"exits","description":"exits","environments":[]},
  {"expression":"0 * * * *","command":"skipped","description":"skipped","environments":[]},
  {"expression":"0 * * * *","command":"echoes","description":"echoes","environments":[]},
  {"expression":"0 0 * * *","command":"Closure at: src/console/mod.rs:12","description":null,"environments":[]},
  {"expression":"0 0 * * *","command":"Closure at: src/console/mod.rs:14","description":null,"environments":[]},
  {"expression":"0 0 * * *","command":"printf '%s' 'done'","description":null,"environments":[]},
  {"expression":"0 0 * * *","command":"ignored","description":"ignored","environments":[]},
  {"expression":"0 0 * * *","command":"production-only","description":"production-only","environments":["production"]},
  {"expression":"*/5 * * * *","command":"app emails:send '--force'","description":null,"environments":[]}
]"#;

fn workdir() -> &'static PathBuf {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(|| {
        let dir = tempfile::tempdir().unwrap().keep();
        std::fs::write(dir.join("schedule.json"), SCHEDULE).unwrap();
        dir
    })
}

fn provider() -> ScheduleMonitorServiceProvider {
    let json = workdir().join("schedule.json");
    ScheduleMonitorServiceProvider::new()
        .schedule_command("cat", [json])
        .task("emails:send --force", TaskOptions::new().grace_time_in_minutes(10))
        .task(
            "Closure at: src/console/mod.rs:14",
            TaskOptions::new().monitor_name("named-closure"),
        )
        .task("ignored", TaskOptions::new().do_not_monitor())
        .task("echoes", TaskOptions::new().store_output_in_db())
}

fn create() -> Application {
    // each test app writes its own output file: tests run the schedule in parallel
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let output = workdir().join(format!("echoes-{n}.txt"));
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([("DATABASE_URL", "sqlite::memory:")])
        .with_providers(|providers| {
            providers.add(provider());
        })
        .with_schedule(move |schedule, _| {
            schedule.call(|| async {}).name("succeeds").hourly();
            schedule
                .call(|| async { Err::<(), _>(laravel::Error::msg("Something went wrong")) })
                .name("fails")
                .hourly();
            schedule.shell("exit 3").name("exits").hourly();
            schedule
                .call(|| async {})
                .name("skipped")
                .hourly()
                .when(|| async { false });
            schedule
                .shell("echo hello")
                .name("echoes")
                .hourly()
                .send_output_to(output.clone());
        })
        .refresh_database()
        .create()
}

fn names(tasks: &[MonitoredScheduledTask]) -> Vec<&str> {
    tasks.iter().map(|task| task.name.as_str()).collect()
}

#[laravel::test(app = create)]
async fn sync_stores_the_monitored_tasks_of_the_schedule(app: Application) -> laravel::Result<()> {
    app.command("schedule-monitor:sync")
        .await
        .assert_successful()
        .assert_output_contains("All done! Now monitoring 8 scheduled tasks.");

    let tasks = MonitoredScheduledTask::query()
        .order_by(MonitoredScheduledTask::id.asc())
        .get()
        .await?;
    assert_eq!(
        names(&tasks),
        [
            "emails:send --force",
            "succeeds",
            "fails",
            "exits",
            "skipped",
            "echoes",
            "named-closure",
            "printf '%s' 'done'",
        ]
    );

    let command = &tasks[0];
    assert_eq!(command.r#type.as_deref(), Some("command"));
    assert_eq!(command.cron_expression, "* * * * *");
    assert_eq!(command.timezone.as_deref(), Some("UTC"));
    assert_eq!(command.grace_time_in_minutes, 10);

    assert_eq!(tasks[1].r#type, None);
    assert_eq!(tasks[1].grace_time_in_minutes, 5);
    assert_eq!(tasks[6].r#type.as_deref(), Some("closure"));

    Ok(())
}

#[laravel::test(app = create)]
async fn sync_removes_tasks_that_left_the_schedule_unless_kept(app: Application) -> laravel::Result<()> {
    create!(MonitoredScheduledTask {
        name: "old",
        cron_expression: "* * * * *",
        grace_time_in_minutes: 5,
    })
    .await?;

    app.command("schedule-monitor:sync --keep-old")
        .await
        .assert_successful();
    assert!(MonitoredScheduledTask::find_by_name("old").await?.is_some());

    app.command("schedule-monitor:sync").await.assert_successful();
    assert!(MonitoredScheduledTask::find_by_name("old").await?.is_none());

    Ok(())
}

#[laravel::test(app = create)]
async fn sync_updates_an_existing_task(app: Application) -> laravel::Result<()> {
    let existing = create!(MonitoredScheduledTask {
        name: "succeeds",
        cron_expression: "1 1 1 1 1",
        grace_time_in_minutes: 1,
    })
    .await?;

    app.command("schedule-monitor:sync").await.assert_successful();

    let task = MonitoredScheduledTask::find_by_name("succeeds").await?.unwrap();
    assert_eq!(task.id, existing.id);
    assert_eq!(task.cron_expression, "0 * * * *");
    assert_eq!(task.grace_time_in_minutes, 5);

    Ok(())
}

async fn log_items(name: &str) -> laravel::Result<Vec<MonitoredScheduledTaskLogItem>> {
    let mut items = MonitoredScheduledTask::find_by_name(name)
        .await?
        .unwrap()
        .log_items()
        .await?;
    items.reverse();
    Ok(items)
}

fn types(items: &[MonitoredScheduledTaskLogItem]) -> Vec<&str> {
    items.iter().map(|item| item.r#type.as_str()).collect()
}

#[laravel::test(app = create)]
async fn running_the_schedule_logs_each_monitored_task(app: Application) -> laravel::Result<()> {
    app.command("schedule-monitor:sync").await.assert_successful();
    app.travel_to("2026-12-02T10:00:00Z".parse::<Timestamp>().unwrap());

    app.command("schedule:run").await.assert_exit_code(1);

    let succeeded = log_items("succeeds").await?;
    assert_eq!(types(&succeeded), ["starting", "finished"]);
    let meta = succeeded[1].meta.clone().unwrap();
    assert_eq!(meta["exit_code"], json!(0));
    assert!(meta["runtime"].is_number());
    assert_eq!(meta["output"], json!(null));
    if cfg!(target_os = "linux") {
        assert!(meta["memory"].as_u64().unwrap() > 0);
        assert!(succeeded[0].meta.clone().unwrap()["memory"].as_u64().unwrap() > 0);
    }
    let task = MonitoredScheduledTask::find_by_name("succeeds").await?.unwrap();
    assert!(task.last_started_at.is_some());
    assert!(task.last_finished_at.is_some());
    assert_eq!(task.last_failed_at, None);

    let failed = log_items("fails").await?;
    assert_eq!(types(&failed), ["starting", "failed"]);
    assert_eq!(
        failed[1].meta,
        Some(json!({ "failure_message": "Something went wrong" }))
    );
    let task = MonitoredScheduledTask::find_by_name("fails").await?.unwrap();
    assert!(task.last_failed_at.is_some());
    assert_eq!(task.last_finished_at, None);

    let exited = log_items("exits").await?;
    assert_eq!(types(&exited), ["starting", "failed"]);
    assert_eq!(exited[1].meta.clone().unwrap()["exit_code"], json!(3));

    let skipped = log_items("skipped").await?;
    assert_eq!(types(&skipped), ["skipped"]);
    assert_eq!(skipped[0].meta, None);
    assert!(
        MonitoredScheduledTask::find_by_name("skipped")
            .await?
            .unwrap()
            .last_skipped_at
            .is_some()
    );

    let echoed = log_items("echoes").await?;
    assert_eq!(types(&echoed), ["starting", "finished"]);
    assert_eq!(echoed[1].meta.clone().unwrap()["output"], json!("hello\n"));

    Ok(())
}

#[laravel::test(app = create)]
async fn tasks_that_are_not_synced_are_not_logged(app: Application) -> laravel::Result<()> {
    app.travel_to("2026-12-02T10:00:00Z".parse::<Timestamp>().unwrap());
    app.command("schedule:run").await.assert_exit_code(1);

    assert_eq!(MonitoredScheduledTaskLogItem::query().count().await?, 0);

    Ok(())
}

#[laravel::test(app = create)]
async fn list_shows_monitored_ready_unnamed_and_duplicate_tasks(app: Application) -> laravel::Result<()> {
    app.command("schedule-monitor:list")
        .await
        .assert_successful()
        .assert_output_contains("There currently are no tasks being monitored!")
        .assert_output_contains("These tasks will be monitored after running: schedule-monitor:sync")
        .assert_output_contains("emails:send --force (command)")
        .assert_output_contains("Unnamed Tasks")
        .assert_output_contains("Closure at: src/console/mod.rs:12 (closure)")
        .assert_output_contains("Duplicate Tasks")
        .assert_output_contains("*/5 * * * *")
        .assert_output_missing("ignored")
        .assert_output_missing("production-only");

    app.travel_to("2026-12-02T10:30:00Z".parse::<Timestamp>().unwrap());
    app.command("schedule-monitor:sync").await.assert_successful();
    let mut task = MonitoredScheduledTask::find_by_name("succeeds").await?.unwrap();
    let finished: Timestamp = "2026-12-02T08:00:00Z".parse().unwrap();
    task.update().last_finished_at(finished).await?;

    app.command("schedule-monitor:list")
        .await
        .assert_successful()
        .assert_output_contains("Monitored Tasks")
        .assert_output_contains("⇁ Finished at: 2026-12-02 08:00:00")
        .assert_output_contains("⇁ Next run: 2026-12-02 11:00:00   ⇁ Grace time: 5 minutes")
        .assert_output_contains("⇁ Late: the last run didn't finish on time.")
        .assert_output_missing("These tasks will be monitored");

    Ok(())
}

#[laravel::test(app = create)]
async fn a_task_that_finished_its_last_run_is_not_late(app: Application) -> laravel::Result<()> {
    app.travel_to("2026-12-02T10:30:00Z".parse::<Timestamp>().unwrap());
    app.command("schedule-monitor:sync").await.assert_successful();
    let mut task = MonitoredScheduledTask::find_by_name("succeeds").await?.unwrap();
    let finished: Timestamp = "2026-12-02T10:00:05Z".parse().unwrap();
    task.update().last_finished_at(finished).await?;

    app.command("schedule-monitor:list")
        .await
        .assert_successful()
        .assert_output_missing("Late:");

    Ok(())
}

#[laravel::test(app = create)]
async fn prune_deletes_log_items_older_than_the_configured_days(app: Application) -> laravel::Result<()> {
    app.travel_to("2026-12-02T10:00:00Z".parse::<Timestamp>().unwrap());
    let task = create!(MonitoredScheduledTask {
        name: "task",
        cron_expression: "* * * * *",
        grace_time_in_minutes: 5,
    })
    .await?;
    let now = laravel::now();
    for days in [31, 30, 29] {
        let created_at = now.minus(days.days()).timestamp();
        create!(MonitoredScheduledTaskLogItem {
            monitored_scheduled_task_id: task.id,
            r#type: "finished",
            created_at,
        })
        .await?;
    }

    assert_eq!(
        laravel::config()
            .section::<ScheduleMonitorConfig>()
            .delete_log_items_older_than_days,
        30
    );
    assert_eq!(MonitoredScheduledTaskLogItem::prune().await?, 2);
    assert_eq!(MonitoredScheduledTaskLogItem::query().count().await?, 1);

    Ok(())
}

#[laravel::test(app = create)]
async fn deleting_a_task_deletes_its_log_items(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let task = create!(MonitoredScheduledTask {
        name: "task",
        cron_expression: "* * * * *",
        grace_time_in_minutes: 5,
    })
    .await?;
    task.create_log_item(laravel_schedule_monitor::LogItemType::Starting, None)
        .await?;

    task.delete().await?;

    assert_eq!(MonitoredScheduledTaskLogItem::query().count().await?, 0);

    Ok(())
}
