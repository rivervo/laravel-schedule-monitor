//! The models: `Spatie\ScheduleMonitor\Models`.

use laravel::model::{create, model};
use laravel::time::{Dates, Timestamp, ToSpan};
use serde_json::Value as Json;

/// A monitored task: a row of the `monitored_scheduled_tasks` table.
#[model(table = "monitored_scheduled_tasks")]
pub struct MonitoredScheduledTask {
    pub id: i64,
    pub name: String,
    pub r#type: Option<String>,
    pub cron_expression: String,
    pub timezone: Option<String>,
    pub ping_url: Option<String>,
    pub last_started_at: Option<Timestamp>,
    pub last_finished_at: Option<Timestamp>,
    pub last_failed_at: Option<Timestamp>,
    pub last_skipped_at: Option<Timestamp>,
    pub registered_on_oh_dear_at: Option<Timestamp>,
    pub last_pinged_at: Option<Timestamp>,
    pub grace_time_in_minutes: i32,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}

/// What a log item records: the `TYPE_*` constants of `MonitoredScheduledTaskLogItem`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogItemType {
    /// `starting`
    Starting,
    /// `finished`
    Finished,
    /// `failed`
    Failed,
    /// `skipped`
    Skipped,
}

impl LogItemType {
    /// The value of the `type` column.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Starting => "starting",
            Self::Finished => "finished",
            Self::Failed => "failed",
            Self::Skipped => "skipped",
        }
    }
}

/// A start, finish, failure, or skip of a monitored task: a row of the
/// `monitored_scheduled_task_log_items` table.
#[model(table = "monitored_scheduled_task_log_items")]
pub struct MonitoredScheduledTaskLogItem {
    pub id: i64,
    pub monitored_scheduled_task_id: i64,
    pub r#type: String,
    pub meta: Option<Json>,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}

impl MonitoredScheduledTask {
    /// The monitored task with this name: `findByName`.
    ///
    /// # Errors
    ///
    /// Fails when the query fails.
    pub async fn find_by_name(name: &str) -> laravel::Result<Option<Self>> {
        Self::query().filter(Self::name.eq(name)).first().await
    }

    /// The task's log items, newest first: `logItems`.
    ///
    /// # Errors
    ///
    /// Fails when the query fails.
    pub async fn log_items(&self) -> laravel::Result<Vec<MonitoredScheduledTaskLogItem>> {
        MonitoredScheduledTaskLogItem::query()
            .filter(MonitoredScheduledTaskLogItem::monitored_scheduled_task_id.eq(self.id))
            .order_by(MonitoredScheduledTaskLogItem::id.desc())
            .get()
            .await
    }

    /// Adds a log item of this type with its meta: `createLogItem` and `updateMeta`.
    ///
    /// # Errors
    ///
    /// Fails when the insert fails.
    pub async fn create_log_item(
        &self,
        r#type: LogItemType,
        meta: Option<Json>,
    ) -> laravel::Result<MonitoredScheduledTaskLogItem> {
        let task_id = self.id;
        let r#type = r#type.as_str();
        create!(MonitoredScheduledTaskLogItem {
            monitored_scheduled_task_id: task_id,
            r#type,
            meta,
        })
        .await
    }
}

impl MonitoredScheduledTaskLogItem {
    /// Deletes the log items created `delete_log_items_older_than_days` days ago or earlier, and
    /// returns how many it deleted: the model's `prunable()`, which `model:prune` runs in the PHP
    /// package. Schedule it in your application.
    ///
    /// # Errors
    ///
    /// Fails when the query fails.
    pub async fn prune() -> laravel::Result<u64> {
        let days = crate::config::current().delete_log_items_older_than_days;
        let cut_off = laravel::now().minus(days.days()).timestamp();

        Self::query().filter(Self::created_at.le(cut_off)).delete().await
    }
}
