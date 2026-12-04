//! The service provider and the per-task options: `ScheduleMonitorServiceProvider` and the
//! `monitorName`, `graceTimeInMinutes`, `doNotMonitor`, and `storeOutputInDb` macros.

use std::collections::HashMap;
use std::ffi::OsString;
use std::sync::Arc;

use laravel::config::{Config, Env};
use laravel::container::Registrar;
use laravel::foundation::ServiceProvider;

/// The monitor's options for one scheduled task: the scheduler macros of the PHP package.
///
/// ```
/// use laravel_schedule_monitor::TaskOptions;
///
/// let options = TaskOptions::new().monitor_name("send-emails").grace_time_in_minutes(10);
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TaskOptions {
    pub(crate) monitor_name: Option<String>,
    pub(crate) grace_time_in_minutes: Option<i32>,
    pub(crate) do_not_monitor: Option<bool>,
    pub(crate) store_output_in_db: Option<bool>,
}

impl TaskOptions {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Monitors the task under this name: `->monitorName()`.
    #[must_use]
    pub fn monitor_name(mut self, name: impl Into<String>) -> Self {
        self.monitor_name = Some(name.into());
        self
    }

    /// The minutes the task may run past its expected time before it's late:
    /// `->graceTimeInMinutes()`.
    #[must_use]
    pub const fn grace_time_in_minutes(mut self, minutes: i32) -> Self {
        self.grace_time_in_minutes = Some(minutes);
        self
    }

    /// Doesn't monitor the task: `->doNotMonitor()`.
    #[must_use]
    pub const fn do_not_monitor(self) -> Self {
        self.do_not_monitor_if(true)
    }

    /// Doesn't monitor the task when `value` is `true`: `->doNotMonitor($bool)`.
    #[must_use]
    pub const fn do_not_monitor_if(mut self, value: bool) -> Self {
        self.do_not_monitor = Some(value);
        self
    }

    /// Stores the task's output in the `output` meta of its finished and failed log items:
    /// `->storeOutputInDb()`.
    ///
    /// The task must write its output to a file with `send_output_to` or `append_output_to`:
    /// the monitor reads that file.
    #[must_use]
    pub const fn store_output_in_db(self) -> Self {
        self.store_output_in_db_if(true)
    }

    /// Stores the task's output when `value` is `true`: `->storeOutputInDb($bool)`.
    #[must_use]
    pub const fn store_output_in_db_if(mut self, value: bool) -> Self {
        self.store_output_in_db = Some(value);
        self
    }
}

/// The monitor's service: the per-task options and the command that lists the schedule.
///
/// Resolve it with `Inject<ScheduleMonitor>`.
#[derive(Debug, Clone)]
pub struct ScheduleMonitor {
    tasks: Arc<HashMap<String, TaskOptions>>,
    schedule_command: Option<(OsString, Vec<OsString>)>,
}

impl ScheduleMonitor {
    /// The options of the task with this name, as `schedule:list` shows it.
    #[must_use]
    pub fn options(&self, task: &str) -> TaskOptions {
        self.tasks.get(task).cloned().unwrap_or_default()
    }

    /// The program and arguments that print the schedule as JSON: the application's own binary
    /// with `schedule:list --json`, unless the provider sets another.
    ///
    /// # Errors
    ///
    /// Fails when the path of the running binary is unknown.
    pub fn schedule_command(&self) -> laravel::Result<(OsString, Vec<OsString>)> {
        if let Some(command) = &self.schedule_command {
            return Ok(command.clone());
        }

        Ok((
            std::env::current_exe()?.into_os_string(),
            vec!["schedule:list".into(), "--json".into()],
        ))
    }
}

/// Registers the configuration, the migration, the commands, the listeners that log each task's
/// lifecycle, and the per-task options.
///
/// ```ignore
/// use laravel_schedule_monitor::{ScheduleMonitorServiceProvider, TaskOptions};
///
/// Application::configure()
///     .with_providers(|providers| {
///         providers.add(
///             ScheduleMonitorServiceProvider::new()
///                 .task("emails:send", TaskOptions::new().grace_time_in_minutes(10)),
///         );
///     })
/// ```
#[derive(Debug, Clone)]
pub struct ScheduleMonitorServiceProvider {
    tasks: HashMap<String, TaskOptions>,
    schedule_command: Option<(OsString, Vec<OsString>)>,
    registers_migrations: bool,
}

impl Default for ScheduleMonitorServiceProvider {
    fn default() -> Self {
        Self {
            tasks: HashMap::new(),
            schedule_command: None,
            registers_migrations: true,
        }
    }
}

impl ScheduleMonitorServiceProvider {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the options of the scheduled task with this name, the name `schedule:list` shows: the
    /// name given with `name`, or else the command line, the program with its arguments, the
    /// shell command, the job, or the callback's path.
    #[must_use]
    pub fn task(mut self, name: impl Into<String>, options: TaskOptions) -> Self {
        self.tasks.insert(name.into(), options);
        self
    }

    /// Runs this program instead of the application's own binary with `schedule:list --json` to
    /// read the schedule. It must print the JSON of `schedule:list --json`.
    #[must_use]
    pub fn schedule_command<I, S>(mut self, program: impl Into<OsString>, arguments: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<OsString>,
    {
        self.schedule_command = Some((program.into(), arguments.into_iter().map(Into::into).collect()));
        self
    }

    /// Doesn't register the migration of the tables, for an application that runs its own copy.
    #[must_use]
    pub const fn ignore_migrations(mut self) -> Self {
        self.registers_migrations = false;
        self
    }
}

laravel::db::migrations!(fn migrations = "database/migrations");

impl ServiceProvider for ScheduleMonitorServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        config.discover(env!("CARGO_CRATE_NAME"), env);
    }

    fn register(&self, app: &mut Registrar) {
        app.instance(ScheduleMonitor {
            tasks: Arc::new(self.tasks.clone()),
            schedule_command: self.schedule_command.clone(),
        });

        if self.registers_migrations {
            app.migrations().add(migrations());
        }

        app.discover(env!("CARGO_CRATE_NAME"));
    }
}
