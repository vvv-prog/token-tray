# Security policy / 安全政策

## Reporting a vulnerability

If you suspect TokenTray has exposed credentials, contacted an unexpected host or run an unintended executable, please report it privately.

1. On GitHub, open **Security → Report a vulnerability** if available. See [GitHub’s private reporting guide](https://docs.github.com/en/code-security/security-advisories/guidance-on-reporting-and-writing-information-about-vulnerabilities/privately-reporting-a-security-vulnerability).
2. If the button is missing, open an issue asking for a private reporting channel. **Leave out all vulnerability details** until you have a private channel.
3. In the private report, include the release or commit, operating system and version, affected provider, expected and observed behavior, and minimal steps using dummy data. Coordinate disclosure with the maintainer.

Never attach real tokens, authorization headers, cookies, account IDs, credential files, session logs, databases or memory dumps. Check screenshots and paths for identifying information. If a secret has already been exposed, revoke or rotate it through the provider and invalidate affected sessions.

## macOS preview

The Apple Silicon ZIP is ad hoc signed without notarization. Verify the published checksum and review the [Mac privacy and update guide](macos/README.md) before launching. Only use trusted local CLI installations. Quota checks can run immediately. Automatic CLI updates and background registration are separate choices. If interrupted recovery detects changed files, preserve the journal and report the issue privately.

Starting with 0.4.4, the Mac app checks the public GitHub release list at launch and about every 12 hours while running. This includes Mac previews. See the [Mac guide](macos/README.md#updating-tokentray) to opt out before first launch. Notifications never install an update automatically. Confirm the version before installing. The ZIP and checksum list share a publisher, and an ad hoc signature cannot verify a developer identity. If the update fails verification, stop and review the release before trying again.

## Windows

- Please identify the affected version even if it is an older build. Before the first release, include the commit hash. There is no guaranteed response time or backport schedule.
- All providers are enabled by default. See the [privacy and settings guide](README.md#privacy-and-settings) to disable a provider **before first launch**. A running request can finish after you disable a provider.
- Treat the Antigravity CLI and its search paths as trusted code. If you cannot verify the CLI, disable `antigravity`. The local bridge relaxes certificate checks on loopback. External quota queries use HTTPS.
- Opening the CLI tab runs local commands. Check your PATH, custom tool definitions and package sources first. Eligible built-in updates can run without a second prompt. Daily CLI updates are opt-in. Package managers and native updaters use their own network and installation policies, outside TokenTray’s rollback mechanism.
- TokenTray update checks use the public GitHub repository compiled into the executable. Only the update client follows redirects, limited to allowlisted GitHub HTTPS hosts. It sends no provider credentials. The executable and both checksum sources share the same release trust boundary. A compromised publisher could replace all three. Protect release tags and workflow permissions.
- Compare `Get-FileHash .\token-tray.exe -Algorithm SHA256` with `SHA256SUMS.txt`. For the installer, compare `Get-FileHash .\token-tray-setup-x64.exe -Algorithm SHA256` with `SHA256SUMS-setup.txt`. A matching checksum alone cannot establish who published the file.

## 安全漏洞报告

如果怀疑 TokenTray 泄露凭据、连接了意外的主机或运行了非预期的程序，请私下报告。

1. 若 GitHub 仓库已启用私密报告，请选择 **Security → Report a vulnerability**。
2. 若没有该按钮，可在 Issue 中仅询问私密联系方式。**请勿公开漏洞细节或复现步骤。**
3. 私下报告时请注明发布版本或提交哈希、操作系统及版本、受影响的供应商、预期与实际行为，并尽量使用虚构数据提供最简复现步骤。请与维护者协调公开时间。

即使私下报告，也请勿附上真实令牌、认证请求头、Cookie、账号 ID、凭据文件、会话日志、数据库或内存转储。请检查截图和路径中的个人信息。若凭据已经泄露，请及时在供应商端撤销或更换凭据，并注销受影响的会话。

## macOS 预览版

Apple Silicon 安装包使用临时签名，未经公证。请先核对校验值，阅读 [Mac 隐私与更新说明](macos/README.md)，确认本机 CLI 来源可信。启动时可能发起额度查询。自动更新与后台任务注册均需单独开启。恢复过程中若提示文件已被修改，请保留恢复目录并私下报告。

从 0.4.4 起，Mac 应用启动时以及运行期间约每 12 小时会查询一次 GitHub 公开发布列表，包含 Mac 预览版。可按 [Mac 指南](macos/README.md#简体中文)在首次启动前关闭自动检查。点击通知不会自动安装。安装前请核对版本。ZIP 和校验清单来自同一发布者，临时签名无法证明开发者身份。校验失败时请停止安装，先核查发布来源。

## Windows 使用注意事项

- 打开 CLI 管理页时会执行本机命令，请先核对 PATH、自定义工具及软件源。符合条件的内置工具更新无需二次确认。每日自动更新默认关闭。包管理器和工具自带的更新程序按各自的网络和安装策略运行，不适用 TokenTray 自身的回退机制。

- 旧版本也可以报告问题。首次发布前，请提供提交哈希。目前没有固定的响应时限或旧版补丁计划。
- 所有供应商默认启用。如需在首次运行前禁用部分供应商，请参阅[隐私与设置](README.zh-CN.md#隐私与设置)。关闭后，已发出的请求仍可能完成。
- 请确认 Antigravity CLI 及其搜索路径可信。无法确认时，请禁用 `antigravity`。本地桥接仅对回环连接放宽证书校验，外部额度查询使用 HTTPS。
- 更新检查使用编译时指定的 GitHub 公开仓库。仅更新请求会跟随重定向，目标限于允许列表中的 GitHub HTTPS 主机，不携带供应商凭据。安装包及两处校验信息均依赖同一发布方。若发布权限失守，三者可能同时被替换。请保护发布标签和工作流权限。
- 便携版可运行 `Get-FileHash .\token-tray.exe -Algorithm SHA256` 核对 `SHA256SUMS.txt`。安装版可运行 `Get-FileHash .\token-tray-setup-x64.exe -Algorithm SHA256` 核对 `SHA256SUMS-setup.txt`。校验值一致本身无法证明发布者身份。
