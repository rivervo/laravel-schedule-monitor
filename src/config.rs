//! The configuration section: `config/schedule-monitor.php` in the PHP package.

use laravel::config::Section;

/// The schedule monitor's settings, read like `config/schedule-monitor.php`.
///
/// Change any field in your application's `with_config` callback:
///
/// ```ignore
/// use laravel_schedule_monitor::ScheduleMonitorConfig;
///
/// Application::configure()
///     .with_config(|config, _| {
///         config.section_mut::<ScheduleMonitorConfig>().delete_log_items_older_than_days = 7;
///     })
/// ```
#[derive(Debug, Clone, Section)]
pub struct ScheduleMonitorConfig {
    /// How many days of log items [`MonitoredScheduledTaskLogItem::prune`](crate::MonitoredScheduledTaskLogItem::prune)
    /// keeps: `schedule-monitor.delete_log_items_older_than_days`.
    #[section(default = 30)]
    pub delete_log_items_older_than_days: i64,

    /// The `strftime` format of the dates `schedule-monitor:list` shows:
    /// `schedule-monitor.date_format` (`Y-m-d H:i:s` in PHP).
    #[section(default = "%Y-%m-%d %H:%M:%S".to_owned())]
    pub date_format: String,

    /// The minutes a task may run past its expected time before it's late, unless the task sets
    /// its own: `schedule-monitor.oh_dear.grace_time_in_minutes`.
    #[section(default = 5)]
    pub grace_time_in_minutes: i32,
}

pub(crate) fn current() -> ScheduleMonitorConfig {
    laravel::config().section::<ScheduleMonitorConfig>().clone()
}
