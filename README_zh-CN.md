# SSH Switch

极简 Windows SSH 服务开关，使用 Rust 原生 GUI，不重新实现 SSH 协议。

[English](README.md) | [CI 构建](https://github.com/NoRegret-L/ssh-switch/actions) | [版本发布](https://github.com/NoRegret-L/ssh-switch/releases)

## 使用

1. 在 Windows 可选功能中安装 OpenSSH Server。
2. 从成功的 Actions 构建的 Artifacts 或 Releases 下载 x64 EXE。
3. 打开软件，选择 Start、Stop 或 Restart。
4. 需要避免开机自动启动时，将启动类型设为 Manual。
5. 关闭窗口进入托盘，右键托盘菜单可以继续控制服务。

首版为英文界面。无需 WebView 或额外 GUI 运行时；按需申请 UAC 权限。程序退出不会主动停止 SSH 服务，不修改防火墙、SSH 认证或配置文件。服务停止不保证现有会话全部断开。

目前为 MVP，实际 Windows 功能、体积及内存占用尚待验证。
