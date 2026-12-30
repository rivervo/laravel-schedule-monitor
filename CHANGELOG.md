# Changelog

All notable changes to this package are documented here. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow [Semantic Versioning](https://semver.org/).

## Unreleased

## 0.6.0 — 2026-12-30

- Requires laravel-rust 0.7 (`laravel-rust = "0.7"`). There is no release of this crate for laravel-rust 0.6; it moves straight from laravel-rust 0.5 to 0.7. Its models name their tables (`monitored_scheduled_tasks`, `monitored_scheduled_task_log_items`), so 0.6's new plural rules don't change them, and it uses none of the other APIs 0.6 and 0.7 changed, so there are no code changes. Applications follow the [laravel-rust upgrade guide](https://github.com/laravel/rust-framework/blob/v0.7.0/docs/upgrade.md).
- Dependencies: tokio 1.55.1 (lockfile).

## 0.5.0 — 2026-12-24

- Requires laravel-rust 0.5 (`laravel-rust = "0.5"`). The crate uses none of the APIs 0.5 changed (job dispatch returning `Option`, the removed `retry_on_lost_connection`, the new `locale` fields on `config::app::App`), so there are no code changes. Applications follow the [laravel-rust upgrade guide](https://github.com/laravel/rust-framework/blob/v0.5.0/docs/upgrade.md).
- Dependencies: tokio 1.55.0, libc 0.2.192, thiserror 2.0.24, uuid 1.30.0 (lockfile).

## 0.4.0 — 2026-12-17

- Requires laravel-rust 0.4 (`laravel-rust = "0.4"`; array choices in validation rules, `load_where` on models, a lowercase `Ulid` type). The crate uses none of the changed APIs, so there are no code changes; see laravel-rust's upgrade guide for the application side. Support laravel-rust 0.4, thanks @MElkmeshi, #4.
- Updated the locked dependencies, including tokio 1.54.2 (#3).

## 0.3.1 — 2026-12-10

- Updated `cronexpr` to 2.0.

## 0.3.0 — 2026-12-09

- Requires laravel-rust 0.3 (`laravel-rust = "0.3"`; unified database API without sqlx, CSRF mismatches answered with 403). The migration takes `&laravel::db::Connection` instead of the removed `AnyConnection`.

## 0.2.0 — 2026-12-04

- Requires laravel-rust 0.2. Its `laravel::db::migrations!` macro is now declared at module level (`laravel::db::migrations!(fn migrations = "...");`), so applications on laravel-rust 0.1 stay on the previous release.
- shlex 2 (#1).

## 0.1.1 — 2026-12-02

- README: how to test `schedule-monitor:sync` in an application. Inside `cargo test` the running binary is the test harness, so the test application needs a second provider with `schedule_command(..)` reading a saved `schedule:list --json`.

## 0.1.0 — 2026-12-02

First release.
