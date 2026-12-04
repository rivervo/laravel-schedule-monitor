# Laravel Schedule Monitor for Laravel Rust

`laravel-schedule-monitor` is a port of [spatie/laravel-schedule-monitor](https://github.com/spatie/laravel-schedule-monitor) to [Laravel Rust](https://crates.io/crates/laravel-rust). It logs every start, finish, failure, and skip of your scheduled tasks in the database, and `schedule-monitor:list` shows when each task last ran and whether it's late.

> [!NOTE]
> This is a community port maintained by [Rivervo](https://github.com/rivervo). It is not an official Spatie package. It follows spatie/laravel-schedule-monitor **4.3.4**: the same two tables and columns, the same commands and settings, and the same log items and meta, with Rust naming. All credit for the design goes to [Spatie](https://spatie.be) and the package's contributors.
>
> This version ports the core of the package. [Not yet ported](#not-yet-ported-planned-for-a-later-release) lists what follows in a later release.

- [Installation](#installation)
- [Usage](#usage)
- [Customizing monitored tasks](#customizing-monitored-tasks)
- [How the monitor reads your schedule](#how-the-monitor-reads-your-schedule)
- [Cleaning the log](#cleaning-the-log)
- [Configuration](#configuration)
- [Differences from spatie/laravel-schedule-monitor](#differences-from-spatielaravel-schedule-monitor)
- [Not yet ported (planned for a later release)](#not-yet-ported-planned-for-a-later-release)
- [Testing](#testing)
- [License](#license)

## Installation

```shell
cargo add laravel-schedule-monitor
```

Your application selects its database driver on `laravel-rust` as usual. When nothing else does, enable one of this crate's `sqlite`, `postgres`, or `mysql` features.

Register the provider in `src/app.rs`:

```rust
use laravel_schedule_monitor::ScheduleMonitorServiceProvider;

Application::configure()
    .with_providers(|providers| {
        providers.add(ScheduleMonitorServiceProvider::new());
    })
```

The provider registers the migration of the `monitored_scheduled_tasks` and `monitored_scheduled_task_log_items` tables. Run it:

```shell
laravel migrate
```

Call `ignore_migrations()` on the provider if your application runs its own copy of the migration.

## Usage

Whenever you deploy, sync your schedule with the monitor:

```shell
laravel schedule-monitor:sync
```

It stores every task of your schedule that runs in the current environment, with its name, type, cron expression, timezone, and grace time, and removes the monitored tasks that are no longer in the schedule. Pass `--keep-old` to keep them.

From then on, each run of a monitored task adds log items to `monitored_scheduled_task_log_items`:

| Type | When | Meta |
| --- | --- | --- |
| `starting` | The task starts. | `memory` |
| `finished` | The task ends without an error. | `runtime`, `exit_code`, `memory`, `output` |
| `failed` | The task exits with a nonzero code. | `runtime`, `exit_code`, `memory`, `output` |
| `failed` | The task fails in any other way, such as a callback returning an error. | `failure_message`, cut to 255 characters |
| `skipped` | A `when` or `skip` predicate, another runner, or an overlap lock skips the task. | none |

The task's `last_started_at`, `last_finished_at`, `last_failed_at`, and `last_skipped_at` columns record the latest of each. The monitor listens to the scheduler's [events](https://github.com/laravel/rust-framework/blob/0.x/docs/scheduling.md#lifecycle-events), so you don't change your tasks.

To see the monitored tasks, when they last started, finished, and failed, when they run next, and which are late:

```shell
laravel schedule-monitor:list
```

A task is late when its last run didn't finish by its next expected run plus its grace time. The list also shows the tasks that `schedule-monitor:sync` hasn't stored yet, the tasks without a name, and the tasks whose name another task already has.

The models are `MonitoredScheduledTask` and `MonitoredScheduledTaskLogItem`. `MonitoredScheduledTask::find_by_name` and `log_items` work as `findByName` and `logItems` do in PHP.

## Customizing monitored tasks

In PHP you chain `monitorName`, `graceTimeInMinutes`, `doNotMonitor`, and `storeOutputInDb` on a scheduled task. In this version you set them on the provider, by the task's name as `schedule:list` shows it: the name given with `name`, or else the command line, the program with its arguments, the shell command, the job, or the callback's path.

```rust
use laravel_schedule_monitor::{ScheduleMonitorServiceProvider, TaskOptions};

providers.add(
    ScheduleMonitorServiceProvider::new()
        .task("emails:send --force", TaskOptions::new().monitor_name("send-emails"))
        .task("reports:generate", TaskOptions::new().grace_time_in_minutes(10))
        .task("cache:prune", TaskOptions::new().do_not_monitor())
        .task("backup:run", TaskOptions::new().store_output_in_db()),
);
```

- `monitor_name` monitors the task under another name. Give one to a closure, which otherwise has no stable name, or to tasks that share a name.
- `grace_time_in_minutes` sets how long a task may run past its expected time before it's late. The default is `grace_time_in_minutes` in the configuration, 5 minutes.
- `do_not_monitor` leaves the task out of the monitor.
- `store_output_in_db` stores the task's output in the `output` meta of its finished and failed log items. The task must write its output to a file with `send_output_to` or `append_output_to`, which the monitor reads.

Run `schedule-monitor:sync` again after you change these options.

## How the monitor reads your schedule

Laravel Rust 0.2 doesn't let a package read the schedule inside its own process. So `schedule-monitor:sync` and `schedule-monitor:list` run your application's binary, the one that runs them, with `schedule:list --json`, and read the tasks from its output. This has some limitations:

- The commands start a second process of your application, which boots it once more.
- `schedule:list --json` doesn't say whether a callback is a job, a named callback, a program, or a shell command. So `type` is `command` for an application command, `closure` for a closure without a name, and `NULL` for every other task.
- A task's name is its name in the schedule. An application command without a name is named by its command line, without the `app` prefix and with its words joined by single spaces.
- A closure without a name is listed as `Closure at: src/console/mod.rs:12` and changes its name when its line moves. Like PHP, the monitor treats it as unnamed and doesn't monitor it until you give it a `name` or a `monitor_name`.
- The per-task options are set on the provider by task name instead of on the task.

To run another program, for example in tests, set it on the provider. It must print the JSON of `schedule:list --json`:

```rust
ScheduleMonitorServiceProvider::new().schedule_command("cat", ["tests/schedule.json"])
```

A later release will read the schedule in process with `Schedule::tasks()`, once that API is released in Laravel Rust, and set the options on the task itself. The workaround and these limitations then go away.

## Cleaning the log

`MonitoredScheduledTaskLogItem::prune()` deletes the log items created `delete_log_items_older_than_days` days ago or earlier (30 by default), as `model:prune` does in PHP. Schedule it:

```rust
use laravel_schedule_monitor::MonitoredScheduledTaskLogItem;

schedule
    .call(|| async { MonitoredScheduledTaskLogItem::prune().await.map(drop) })
    .name("schedule-monitor:prune")
    .daily();
```

Deleting a monitored task deletes its log items.

## Configuration

`ScheduleMonitorConfig` is `config/schedule-monitor.php`. Change it in `with_config`:

```rust
use laravel_schedule_monitor::ScheduleMonitorConfig;

Application::configure()
    .with_config(|config, _| {
        config.section_mut::<ScheduleMonitorConfig>().delete_log_items_older_than_days = 7;
    })
```

| Field | Default | PHP |
| --- | --- | --- |
| `delete_log_items_older_than_days` | `30` | `delete_log_items_older_than_days` |
| `date_format` | `%Y-%m-%d %H:%M:%S` | `date_format` (`Y-m-d H:i:s`) |
| `grace_time_in_minutes` | `5` | `oh_dear.grace_time_in_minutes` |

## Differences from spatie/laravel-schedule-monitor

- The schedule is read through `schedule:list --json`, with the limitations [above](#how-the-monitor-reads-your-schedule).
- Per-task options are set on the provider by task name, not chained on the task.
- Laravel Rust's scheduler runs in UTC, so `timezone` is always `UTC`.
- Rust has no `memory_get_usage(true)`. `memory` is the process's resident memory (`VmRSS` in `/proc/self/status`) on Linux, and `null` elsewhere.
- A failed task dispatches both `ScheduledTaskFinished` and `ScheduledTaskFailed` in Laravel Rust. The monitor logs one `failed` item for it, with the meta PHP stores for the same failure: the runtime, exit code, memory, and output for a nonzero exit, or else the failure message.
- `runtime` is in seconds, rounded to two decimals, as in Laravel.
- The date columns are `timestamp` columns, Laravel Rust's type for points in time, instead of `dateTime`.
- `date_format` uses `strftime` syntax.
- `schedule-monitor:list` shows the cron expression instead of a sentence such as "Every minute", and marks a late task with a `Late` line as well as in red.
- Background tasks (`runInBackground`) don't exist in Laravel Rust, so `BackgroundCommandListener` isn't needed.
- Custom model classes (`models` in the config) aren't supported: Rust models aren't swapped at runtime.

## Not yet ported (planned for a later release)

- Reading the schedule in process with `Schedule::tasks()`, and setting the options on the task itself, once Laravel Rust releases that API.
- Oh Dear: syncing with Oh Dear in `schedule-monitor:sync`, the ping jobs, `doNotMonitorAtOhDear`, `schedule-monitor:verify`, the `OhDearPingFailed` event, and the `oh_dear` settings. The `ping_url`, `registered_on_oh_dear_at`, and `last_pinged_at` columns are in the migration already.
- The model factories.

## Testing

```shell
cargo test
```

The tests use SQLite in memory and read the schedule from a JSON file.

### Testing `schedule-monitor:sync` in your application

Inside `cargo test`, the running binary is the test harness, not your application, so `schedule-monitor:sync` can't read the schedule from it and fails. Give your test application a program that prints the schedule instead. Save the output of `schedule:list --json` as a fixture:

```shell
laravel schedule:list --json > tests/fixtures/schedule.json
```

Then add a second `ScheduleMonitorServiceProvider` to the test application, which reads that file. The later provider replaces the first one's settings, so repeat any `task(..)` options your application sets. Call `ignore_migrations()` on it, since the application's own provider registers the migration already:

```rust,ignore
fn app_with_listed_schedule() -> Application {
    app::testing::configure()
        .with_providers(|providers| {
            providers.add(
                ScheduleMonitorServiceProvider::new()
                    .ignore_migrations()
                    .schedule_command("cat", ["tests/fixtures/schedule.json"]),
            );
        })
        .create()
}

#[laravel::test(app = app_with_listed_schedule)]
async fn the_schedule_is_monitored(app: Application) -> laravel::Result<()> {
    app.command("schedule-monitor:sync").await.assert_successful();

    let task = MonitoredScheduledTask::find_by_name("inspire").await?.unwrap();
    assert_eq!(task.cron_expression, "0 * * * *");
    Ok(())
}
```

The program runs from the crate's folder, so the path is relative to it. Update the fixture when you change the schedule. Once a later release reads the schedule in process, this setup is no longer needed.

## License

The MIT License (MIT). See [LICENSE.md](LICENSE.md).
