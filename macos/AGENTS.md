# TokenTray macOS 开发与验收

- 先核对 origin、主线、标签、工作区和未推送提交。保护已有工作，仅改 Mac 相关内容。Windows 源码及发布流程独立维护。
- 在 Mac 上开发时，使用本机 Apple Silicon 编译、测试、真机验收和打包。按 README 执行锁定依赖测试、Clippy、语言和 AppKit 检查，验证更新器、ZIP、权限、签名、许可与 SHA-256。无需触发、等待或重试云端 Mac CI。排队、取消或缺少 Mac CI 结果不阻塞本机开发、合并和发布。
- 仅在 Windows 上开发 macOS 版本时，开发助手须手动触发 macos-ci.yml 验证对应开发分支，核对成功运行的 head SHA 与待验收提交一致。不要根据提交者或分支名猜测开发系统。仅开发 Windows 版无需执行此步骤。
- 合入主线、打标签和正式发布前须获得负责人相应确认。Mac 预发布保持 Windows Latest。发布前核实四个附件及其摘要。不要改用户账号、登录项或升级真实 CLI。
