# SSH Switch

极简 Windows 全盘 SFTP 开关。Rust 原生 GUI，内置 SFTP 服务端，无需 OpenSSH，也不创建 Windows 用户。

[English](README.md) | [正式版](https://github.com/NoRegret-L/ssh-switch/releases)

## 安装（Scoop）

```powershell
scoop bucket add ssh-switch https://github.com/NoRegret-L/ssh-switch.git
scoop install ssh-switch/ssh-switch
ssh-switch
```

升级前退出托盘程序，再执行 `scoop update; scoop update ssh-switch`。

## 使用

1. 输入自定义用户名和密码（至少 15 个字符），确认局域网 IPv4 地址。
2. 点击 Start SFTP。使用另一台电脑的 SFTP 客户端连接 IP、端口 2222、用户名、密码。
3. 根目录下 `/C`、`/D` 等对应本地磁盘，支持上传、下载、新建目录、重命名、删除。
4. 用完点击 Stop SFTP。关闭窗口进入托盘，Exit 退出并关闭服务器。
5. 需要修改账号密码时，关闭服务后编辑再启动。同用户名下密码留空会复用已保存的哈希；换用户名必须输入新密码。

密码与 Windows 登录密码无关，密码哈希及 SSH 主机密钥保存在当前用户注册表。首次连接时应通过可信渠道核验服务器身份。默认仅监听选择的私有 IPv4 地址，不自动修改防火墙；如有需要仅为专用网络配置 TCP 2222 入站规则，不要映射公网端口。

## 安全边界

访问范围遵循当前 Windows 用户权限，不绕过 NTFS。排除网络驱动器、设备路径、备用数据流、重解析点（含 junction 和 OneDrive 占位文件），不提供 Shell 或端口转发。不修改已有 OpenSSH 服务。删除文件不经过回收站。全盘写权限仅供本人可信设备使用，不是安全沙箱；不要默认以管理员身份运行。停止时关闭监听器和连接，已在执行的文件操作可能完成。

CI 自动测试、发布正式版本并更新 Scoop manifest。GUI 与第三方客户端仍需 Windows 实机验证。
