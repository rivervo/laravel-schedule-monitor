use laravel::db::AnyConnection;

pub async fn migrate(db: &AnyConnection) -> laravel::Result<()> {
    db.schema()
        .create("monitored_scheduled_tasks", |table| {
            table.id();

            table.string("name");
            table.string("type").nullable();
            table.string("cron_expression");
            table.string("timezone").nullable();
            table.string("ping_url").nullable();

            table.timestamp("last_started_at").nullable();
            table.timestamp("last_finished_at").nullable();
            table.timestamp("last_failed_at").nullable();
            table.timestamp("last_skipped_at").nullable();

            table.timestamp("registered_on_oh_dear_at").nullable();
            table.timestamp("last_pinged_at").nullable();
            table.integer("grace_time_in_minutes");

            table.timestamps();
        })
        .await?;

    db.schema()
        .create("monitored_scheduled_task_log_items", |table| {
            table.id();

            table
                .foreign_id("monitored_scheduled_task_id")
                .references("monitored_scheduled_tasks")
                .cascade_on_delete()
                .name("fk_scheduled_task_id");

            table.string("type");

            table.json("meta").nullable();

            table.timestamps();
        })
        .await
}
