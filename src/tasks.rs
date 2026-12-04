//! The application's scheduled tasks as the monitor sees them: `Support\ScheduledTasks`.
//!
//! Laravel Rust 0.2 doesn't let a package read the schedule in its own process, so the monitor
//! runs the application's binary with `schedule:list --json` and reads the tasks from its output.

use std::collections::HashSet;

use laravel::schedule::TaskInfo;
use laravel::time::{Dates, Timestamp, ToSpan};
use serde::Deserialize;

use crate::models::MonitoredScheduledTask;
use crate::monitor::{ScheduleMonitor, TaskOptions};

/// One task of `schedule:list --json`.
#[derive(Debug, Clone, Deserialize)]
struct Listed {
    expression: String,
    command: String,
    description: Option<String>,
    #[serde(default)]
    environments: Vec<String>,
}

/// A scheduled task with its monitor options: `Support\ScheduledTasks\Tasks\Task`.
#[derive(Debug, Clone)]
pub struct ScheduledTask {
    key: String,
    unnamed: bool,
    r#type: Option<String>,
    cron_expression: String,
    options: TaskOptions,
    index: usize,
}

impl ScheduledTask {
    fn from_listed(index: usize, listed: Listed, monitor: &ScheduleMonitor) -> Self {
        let (key, unnamed, r#type) = match listed.description {
            Some(name) => (name, false, None),
            None => match listed.command.strip_prefix("app ") {
                Some(line) => (
                    shlex::split(line).map_or_else(|| line.to_owned(), |words| words.join(" ")),
                    false,
                    Some("command".to_owned()),
                ),
                None if listed.command.starts_with("Closure at: ") => {
                    (listed.command, true, Some("closure".to_owned()))
                }
                None => (listed.command, false, None),
            },
        };
        let options = monitor.options(&key);

        Self {
            key,
            unnamed,
            r#type,
            cron_expression: listed.expression,
            options,
            index,
        }
    }

    /// The task's name in the schedule, which the provider's `task` options use.
    #[must_use]
    pub fn key(&self) -> &str {
        &self.key
    }

    /// The name the task is monitored under: its `monitor_name`, or else its name in the
    /// schedule, cut to 255 characters. `None` for a closure without a name, as in PHP.
    #[must_use]
    pub fn name(&self) -> Option<String> {
        let name = match &self.options.monitor_name {
            Some(name) => name.clone(),
            None if self.unnamed => return None,
            None => self.key.clone(),
        };

        Some(name.chars().take(255).collect())
    }

    /// `command` for an application command and `closure` for a closure without a name. `None`
    /// when `schedule:list --json` doesn't tell: a job, a named callback, a program, or a shell
    /// command.
    #[must_use]
    pub fn r#type(&self) -> Option<&str> {
        self.r#type.as_deref()
    }

    /// The five-field cron expression.
    #[must_use]
    pub fn cron_expression(&self) -> &str {
        &self.cron_expression
    }

    /// The scheduler's timezone, which is always UTC in Laravel Rust.
    #[must_use]
    pub fn timezone(&self) -> &'static str {
        "UTC"
    }

    /// Whether the task is monitored: not `do_not_monitor`.
    #[must_use]
    pub fn should_monitor(&self) -> bool {
        !self.options.do_not_monitor.unwrap_or(false)
    }

    /// Whether the task's output goes into its log items.
    #[must_use]
    pub fn store_output_in_db(&self) -> bool {
        self.options.store_output_in_db.unwrap_or(false)
    }

    /// The task's grace time, or else the configured one.
    #[must_use]
    pub fn grace_time_in_minutes(&self) -> i32 {
        self.options
            .grace_time_in_minutes
            .unwrap_or_else(|| crate::config::current().grace_time_in_minutes)
    }

    /// The first run after `after`, in UTC: `nextRunAt`.
    #[must_use]
    pub fn next_run_at(&self, after: Timestamp) -> Option<Timestamp> {
        next_run(&self.cron_expression, after)
    }

    /// Whether the task should have finished a run, with its grace time, since it last finished
    /// or since it was synced: `lastRunFinishedTooLate`.
    #[must_use]
    pub fn last_run_finished_too_late(&self, monitored: &MonitoredScheduledTask) -> bool {
        let Some(last_finished_at) = monitored
            .last_finished_at
            .or_else(|| monitored.created_at.map(|created| created.minus(1.seconds())))
        else {
            return false;
        };
        let Some(expected) = self.next_run_at(last_finished_at) else {
            return false;
        };

        expected.plus(i64::from(self.grace_time_in_minutes()).minutes()) < laravel::now().timestamp()
    }

    /// Whether the last run failed: `lastRunFailed`.
    #[must_use]
    pub fn last_run_failed(monitored: &MonitoredScheduledTask) -> bool {
        let Some(failed_at) = monitored.last_failed_at else {
            return false;
        };
        let Some(started_at) = monitored.last_started_at else {
            return true;
        };

        failed_at > started_at.minus(1.seconds())
    }
}

/// The tasks of the application's schedule: `Support\ScheduledTasks\ScheduledTasks`.
#[derive(Debug, Clone)]
pub struct ScheduledTasks {
    tasks: Vec<ScheduledTask>,
}

impl ScheduledTasks {
    /// Reads the schedule by running the [`ScheduleMonitor::schedule_command`] and keeps the
    /// tasks that run in the current environment: `createForSchedule`.
    ///
    /// # Errors
    ///
    /// Fails when the command can't start, fails, or doesn't print the schedule's JSON.
    pub async fn for_schedule(monitor: &ScheduleMonitor) -> laravel::Result<Self> {
        let (program, arguments) = monitor.schedule_command()?;
        let output = tokio::process::Command::new(&program)
            .args(&arguments)
            .current_dir(&laravel::config().app.base_path)
            .stdin(std::process::Stdio::null())
            .output()
            .await?;
        if !output.status.success() {
            return Err(laravel::Error::msg(format!(
                "`{} schedule:list --json` failed with {}: {}",
                program.to_string_lossy(),
                output.status,
                String::from_utf8_lossy(&output.stderr).trim(),
            )));
        }

        // The JSON is the whole output, or its last line when the application logs to stdout too.
        let stdout = String::from_utf8_lossy(&output.stdout);
        let listed: Vec<Listed> = match serde_json::from_str(stdout.trim()) {
            Ok(listed) => listed,
            Err(error) => {
                let line = stdout.lines().rev().find(|line| line.trim_start().starts_with('['));
                serde_json::from_str(line.ok_or(error)?)?
            }
        };

        Ok(Self::from_listed(listed, monitor))
    }

    fn from_listed(listed: Vec<Listed>, monitor: &ScheduleMonitor) -> Self {
        let env = laravel::config().app.env.as_str().to_owned();
        let tasks = listed
            .into_iter()
            .filter(|task| task.environments.is_empty() || task.environments.contains(&env))
            .enumerate()
            .map(|(index, task)| ScheduledTask::from_listed(index, task, monitor))
            .collect();

        Self { tasks }
    }

    /// Every task.
    #[must_use]
    pub fn all(&self) -> &[ScheduledTask] {
        &self.tasks
    }

    /// The monitored tasks with a name, the first of each name: `uniqueTasks`.
    #[must_use]
    pub fn unique_tasks(&self) -> Vec<&ScheduledTask> {
        let mut seen = HashSet::new();
        self.tasks
            .iter()
            .filter(|task| task.should_monitor())
            .filter(|task| task.name().is_some_and(|name| seen.insert(name)))
            .collect()
    }

    /// The monitored tasks whose name an earlier task already has: `duplicateTasks`.
    #[must_use]
    pub fn duplicate_tasks(&self) -> Vec<&ScheduledTask> {
        let unique: HashSet<usize> = self.unique_tasks().iter().map(|task| task.index).collect();
        self.tasks
            .iter()
            .filter(|task| task.should_monitor() && task.name().is_some() && !unique.contains(&task.index))
            .collect()
    }

    /// The tasks without a name: `unnamedTasks`.
    #[must_use]
    pub fn unnamed_tasks(&self) -> Vec<&ScheduledTask> {
        self.tasks.iter().filter(|task| task.name().is_none()).collect()
    }
}

/// The names the task of a scheduler event may have in `schedule:list --json`.
pub(crate) fn event_keys(info: &TaskInfo) -> Vec<String> {
    let mut keys = vec![info.name.clone()];
    if let Some(command) = &info.command {
        let mut words = vec![command.clone()];
        words.extend(info.arguments.iter().cloned());
        keys.push(words.join(" "));

        let mut line = command.clone();
        for argument in &info.arguments {
            line.push_str(" '");
            line.push_str(&argument.replace('\'', "'\\''"));
            line.push('\'');
        }
        keys.push(line);
    }
    keys
}

/// The first time after `after` that a five-field cron expression matches, in UTC, like the
/// scheduler.
fn next_run(expression: &str, after: Timestamp) -> Option<Timestamp> {
    let fields: Vec<String> = expression.split_whitespace().map(str::to_owned).collect();
    let fields: [String; 5] = fields.try_into().ok()?;
    let parse = |fields: &[String; 5]| cronexpr::parse_crontab(&format!("{} UTC", fields.join(" "))).ok();

    // Separate restricted day fields so they keep cron's union semantics, as the scheduler does.
    let expressions = if fields[2] != "*" && fields[4] != "*" {
        let mut month_days = fields.clone();
        "*".clone_into(&mut month_days[4]);
        let mut week_days = fields.clone();
        "*".clone_into(&mut week_days[2]);
        vec![parse(&month_days), parse(&week_days)]
    } else {
        vec![parse(&fields)]
    };
    let after = cronexpr::jiff::Timestamp::from_nanosecond(after.as_nanosecond()).ok()?;

    let next = expressions
        .into_iter()
        .flatten()
        .filter_map(|expression| expression.find_next(after).ok())
        .map(|next| next.timestamp().as_nanosecond())
        .min()?;

    Timestamp::from_nanosecond(next).ok()
}
