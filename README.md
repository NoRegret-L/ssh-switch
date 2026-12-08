# SSH Switch

[![Windows CI](https://github.com/NoRegret-L/ssh-switch/actions/workflows/ci.yml/badge.svg)](https://github.com/NoRegret-L/ssh-switch/actions/workflows/ci.yml)
[![MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

**One-click control for Windows OpenSSH Server.** Native Rust desktop app, no web runtime or bundled SSH implementation.

[简体中文](README_zh-CN.md) | [CI builds](https://github.com/NoRegret-L/ssh-switch/actions) | [Releases](https://github.com/NoRegret-L/ssh-switch/releases)

## Features (initial implementation)

- Start, stop, restart the Windows `sshd` service.
- See service status and change its startup type (Manual or Automatic).
- Hide to the notification area; use its right-click menu to control SSH.
- Run without elevation until a service operation requires UAC.
- Detect missing OpenSSH Server and provide installation guidance.

This is an early MVP. Compilation, actual Windows behavior and resource use must be verified before a stable release.

## Use

1. Install the Windows OpenSSH Server optional feature if it is missing.
2. Download the portable x64 EXE from a successful GitHub Actions run (Artifacts) or a tagged release.
3. Open the app. Set Manual startup if you want SSH to stay off after a normal reboot. Select Start or Stop as needed.

Right-click the tray icon to reopen the window or exit. Closing the app does not stop the SSH service.

## Security

Only the local `sshd` service is controlled. No SSH credentials are collected; no firewall rules, authentication settings or SSH config are changed. Starting SSH can expose a network service if the host firewall permits it. Service-running status does not guarantee remote connectivity. Stopping the service does not promise termination of every established SSH session.

## Build

On Windows with Rust stable and MSVC build tools:

    cargo test
    cargo build --release

CI uses one Windows job for checks, cached dependencies and portable builds. Tagging a version after CI passes creates a release with an EXE and SHA256 checksum.

## Architecture

- `state.rs`: service state and fixed action allowlist.
- `service.rs`: SCM queries, worker-side service transitions and on-demand UAC.
- `ui.rs`: native window and tray, periodic SCM synchronization.
- `main.rs`: application entry and restricted helper dispatch.

Native Windows GUI provides the window and tray; windows-service wraps SCM; windows-sys is used for a narrowly scoped startup-type update and UAC. The initial GUI refreshes every two seconds; event-driven SCM notifications, localization, a custom icon and footprint measurements are future work.

MIT licensed.
