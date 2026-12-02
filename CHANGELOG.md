# Changelog

All notable changes to this package are documented here. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow [Semantic Versioning](https://semver.org/).

## Unreleased

## 0.1.1 — 2026-12-02

- README: how to test `schedule-monitor:sync` in an application. Inside `cargo test` the running binary is the test harness, so the test application needs a second provider with `schedule_command(..)` reading a saved `schedule:list --json`.

## 0.1.0 — 2026-12-02

First release.
