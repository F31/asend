# 配对短核对码体验（6 位）

- 时间：2026-12-24
- 目标：减少配对时复制粘贴完整长码的负担，同时保留显式确认与 SPKI/TLS 校验。
- 实现：
  - 核心 `PairingSession::verification_code()`：在收到对端 PairInfo 后，将双方 domain/peer/endpoint/nonce 按无序列出并用 BLAKE3 派生 6 位数字核对码；双方结果一致。
  - CLI `pair` 额外输出 `asend-pair verify_code=NNNNNN`；用户比较两边数字一致后输入 `yes` 即可确认；仍支持粘贴完整对端配对码。
  - 桌面配对 API 返回 `verification_code`；配对卡片显示“核对码（两边应一致）”，点击确认时若未粘贴对端码则使用 TLS 通道中已收到的 `remote_code_preview`，并要求用户先比较两边 6 位数字；保留手动粘贴对端码作为高级/兼容路径。
- 测试：
  - 核心配对测试断言双方 verification_code 相等、6 位数字；
  - CLI 配对回归改为双方核对 verify_code 后输入 `yes` 完成确认并持久化 pending 绑定；
  - 桌面配对快照测试断言双方 verification_code 相等且为 6 位数字；
  - 全量 workspace tests、fmt、clippy -D warnings、OpenSpec strict 126/126 通过；Windows CLI/Desktop release 重建。
- 安全/限制：短码是用户核对用的 SAS 展示，不是替代 TLS/SPKI；仍需用户比较两边数字，不能静默自动确认；主动 MITM 对短码的理论碰撞/枚举风险与完整配对码校验不同，重要场景可继续核对完整配对码/指纹。未实现真正多播自动发现与二维码扫描。
