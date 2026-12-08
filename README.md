# SSH Switch

[![Windows CI](https://github.com/NoRegret-L/ssh-switch/actions/workflows/ci.yml/badge.svg)](https://github.com/NoRegret-L/ssh-switch/actions/workflows/ci.yml)
[![MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

**A tiny Windows SFTP server switch, written in Rust.** No OpenSSH installation, extra Windows user, web runtime or system service required.

[简体中文](README_zh-CN.md) | [Releases](https://github.com/NoRegret-L/ssh-switch/releases)

## Install

```powershell
scoop bucket add ssh-switch https://github.com/NoRegret-L/ssh-switch.git
scoop install ssh-switch/ssh-switch
ssh-switch
```

Exit the app from the tray before running `scoop update; scoop update ssh-switch`. Direct portable EXE download is available in Releases.

## Use

1. Enter an independent username and a password of at least 15 characters.
2. Check the local private IPv4 address and click Start SFTP.
3. On a trusted LAN, connect with WinSCP, FileZilla or another SFTP client, using port **2222** and the configured credentials.
4. Browse the virtual root: `/C`, `/D`, etc. represent local drives; upload, download, rename, create folders or delete files with the app's Windows permissions.
5. Stop SFTP when finished. To change credentials, stop, edit, and restart. Leaving the password blank retains the saved hash only for the same username.

No new Windows account is created. Credentials are independent of Windows. The password verifier (Argon2id) and SSH host key live in the current user's registry, not in the shared filesystem. On first connection, verify the SSH host identity using a trusted connection. The application does not start automatically, modify OpenSSH, request administrator privileges, or change the firewall. Windows Firewall may require allowing TCP 2222 on the **Private** network profile; do not enable public access or forward the port on your router.

Closing the window hides it to the tray. Stop or Exit closes the listener and sessions; an already executing filesystem operation may finish. Access covers local fixed/removable volumes, subject to your current Windows permissions. Network drives, device namespaces, alternate data streams and reparse points (including junctions/OneDrive placeholders) are excluded. No shell, remote commands, port forwarding, chmod/chown or symlink creation. File deletion is permanent, not Recycle Bin. Full-drive write access is powerful; do not share this login with untrusted parties. This is not an OS security sandbox. Do not run as administrator unless you understand the increased access.

## Build and verify

On Windows x64 with Rust stable and MSVC build tools:

```powershell
cargo fmt --all
cargo test --all-targets
cargo build --release
```

CI verifies core path handling and a real loopback password/SFTP round-trip, then builds, publishes the new Cargo version and updates the Scoop manifest with a verified SHA256. The GUI and third-party SFTP clients still require manual Windows testing.

MIT licensed. Uses [russh](https://github.com/Eugeny/russh), [russh-sftp](https://github.com/AspectUnk/russh-sftp), Native Windows GUI, and RustCrypto password-auth.
