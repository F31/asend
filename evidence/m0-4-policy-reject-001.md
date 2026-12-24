# M0.4au 可配置 ManifestPolicy 拒绝入口

- 日期：2026-12-22
- 范围：在落库前以可配置策略审查清单，拒绝时发送 REJECT 并返回 Rejected(code)
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 工具链：rustc/cargo 1.96.0；无新增依赖；无外部服务
- 边界：**未实现异步策略/UI 人工确认、CHECK 异步 60s、COMMITTING 本地阶段保护、正式基准/双机/断电/Windows/NFC/K06/M0 复核仍 NOT_RUN。**

## 变更文件

- `crates/asend-core/src/files.rs`：新增 `ManifestPolicy` trait（`Send + Sync`，review 返回 `Result<(), &'static str>`）与 `AcceptAll` 默认实现。
- `crates/asend-core/src/transfer/receive.rs`：`receive_file_transfer_io` 增加 `policy: Option<&dyn ManifestPolicy>`；在条数/摘要校验后、create_offer 前审查，拒绝发送 `REJECT {transfer_id, code}` 并返回 `FileError::Rejected(code)`。
- `crates/asend-core/src/transfer.rs`：现有入口传 None；新增 `receive_file_transfer_with_policy`、`receive_file_transfer_scheduled_with_policy`。
- `crates/asend-core/tests/m0_4_file_timeouts.rs`：新增 `receiver_policy_reject_sends_code_without_persisting`（先红灯）。

## 验证结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 106 通过（新增 1 测试） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 58 passed, 0 failed |

## 未测项与已知限制

- 策略为同步静态 code；未支持异步策略、用户交互 UI 或人工确认 300s。
- 未提供 `_with_policy + _with_load/_with_timeouts` 组合入口；新入口使用默认超时且未挂 LoadControl。
- 策略错误 code 为 `&'static str` 转 String；未限制 code 长度/标准枚举。
- REJECT 发送失败直接返回发送错误，替代策略错误。
- 未实现 CHECK 异步 60s、COMMITTING 本地阶段保护。
- 正式基准/双机/断电/Windows/NFC/K06/M0 复核 NOT_RUN。
- 回退：还原 files/receive/transfer 与测试改动，删除新 OpenSpec 变更、本证据并还原 WORK/勾选。
