# TokenTray · DeepSeek Harness

This optional Windows Host bundle is maintained with TokenTray. It uses the [Harness plugin mechanism](https://github.com/deepseek-ai/deepseek-harness/blob/c66d0951286d8351e85186dc50d660ae2703ba4c/packages/preset/agent-preset/skills/dsh-doc/references/plugin-development.md) and [account balance service](https://github.com/deepseek-ai/deepseek-harness/blob/c66d0951286d8351e85186dc50d660ae2703ba4c/docs/subsystems/account.md). The integration was tested with a simulated Host. Live sign-in and compatibility with packaged Harness versions remain unverified.

1. Review this directory from the matching release source. Keep a trusted local copy. A Host plugin runs with your account's permissions and can affect all sessions in that profile.
2. In one local Windows Harness profile, choose **Plugins → Add plugin** and select this directory. Approve only if you trust the code. Keep the Host running and sign in there.
3. In TokenTray, open **Quota accounts → DeepSeek → DSH → Save**. The site selector is fixed. The plugin uses the active Harness account. Enable this bundle in only one profile per Windows user.
4. To stop requests, clear the row or disable DeepSeek. Disable or remove the bundle in Harness as well. If your Host lacks the service, choose **API key** in TokenTray instead.

The plugin calls only `ctx.deepseekAccount.getBalance`. A short-lived request in `%LOCALAPPDATA%\token-tray` carries a random identifier. Only status, currencies and decimal recharge and bonus balances enter the reply. Local processes under your Windows user can read or modify these files. The reader removes them after use and the plugin schedules reply cleanup. Abnormal termination can leave files behind. TokenTray waits up to nine seconds. Run `node --test plugins/dsh-balance/test.js` from the repository root for the isolated test.

## 简体中文

这是 TokenTray 提供的可选 Windows Host 插件，使用上方链接所示的 Harness 官方插件机制和余额服务。已用模拟 Host 验证，尚未验证真实登录和各发行版的兼容性。

1. 从相同版本的源码中审阅并保留本目录。Host 插件以当前用户权限运行，会影响该配置下的所有会话。
2. 在本机一个 Harness 配置中打开「插件 → 添加插件」，选中本目录，确认信任后授权。保持 Host 运行，在 Harness 内登录。同一 Windows 用户请只在一个配置中启用此插件。
3. 打开托盘「额度账户 → DeepSeek → DSH → 保存」。站点固定，实际使用 Harness 当前账号。
4. 清除该行或禁用 DeepSeek 可停止请求。请同时在 Harness 中禁用或移除插件。若缺少所需服务，请改选「密钥」。

插件只调用 `ctx.deepseekAccount.getBalance`。临时请求和回复位于 `%LOCALAPPDATA%\token-tray`，使用随机标识关联，只传回状态、币种和充值与赠送余额。当前 Windows 用户下的进程可以读写这些文件。读取后即清理，插件也安排了延迟清理，异常退出可能留下文件。托盘最多等待 9 秒。可在仓库根目录运行 `node --test plugins/dsh-balance/test.js` 进行隔离测试。
