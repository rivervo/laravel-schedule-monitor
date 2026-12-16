# Changelog

All notable changes to this package are documented here. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow [Semantic Versioning](https://semver.org/).

## Unreleased

- Supports laravel-rust 0.4: the requirement is now `>=0.3, <1`. Applications on laravel-rust 0.3 keep working.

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
