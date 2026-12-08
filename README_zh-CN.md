# SSH Switch

极简 Windows SSH 服务开关，使用 Rust 原生 GUI，不重新实现 SSH 协议。

[English](README.md) | [CI 构建](https://github.com/NoRegret-L/ssh-switch/actions) | [版本发布](https://github.com/NoRegret-L/ssh-switch/releases)

## 安装（默认使用 Scoop）

支持 Windows x64，需已安装 [Scoop](https://scoop.sh/)。首次正式版成功发布并生成 manifest 后，执行：

```powershell
scoop bucket add ssh-switch https://github.com/NoRegret-L/ssh-switch.git
scoop install ssh-switch/ssh-switch
ssh-switch
```

更新前先从托盘退出程序：

```powershell
scoop update
scoop update ssh-switch
```

卸载：`scoop uninstall ssh-switch`。Scoop 不会安装、删除或修改 OpenSSH Server 服务。

备用安装方式：[Releases](https://github.com/NoRegret-L/ssh-switch/releases) 下载免安装 EXE。

## 使用

1. 在 Windows 可选功能中安装 OpenSSH Server。
2. 从开始菜单或命令 `ssh-switch` 打开软件。
3. 选择 Start、Stop 或 Restart。
4. 需要避免开机自动启动时，将启动类型设为 Manual。
5. 关闭窗口进入托盘，右键托盘菜单可以继续控制服务。

首版为英文界面。无需 WebView 或额外 GUI 运行时；按需申请 UAC 权限。程序退出不会主动停止 SSH 服务，不修改防火墙、SSH 认证或配置文件。服务停止不保证现有会话全部断开。

目前为 MVP，实际 Windows 功能、体积及内存占用尚待验证。

## 发布

每次发布新版本时提升 Cargo.toml 中的 version，提交到 main；CI 通过后自动生成正式 Release，校验下载文件 SHA256，再更新 Scoop manifest。仅更新 bucket 不重复触发构建。
