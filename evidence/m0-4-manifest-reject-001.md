# M0.4al 清单校验失败 REJECT 帧

- 日期：2026-12-22
- 范围：P06 接收端清单条数/摘要/总字节校验失败时以 REJECT 加原因拒绝
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 工具链：rustc/cargo 1.96.0；无新增依赖；无外部服务
- 边界：**通用可配置策略拒绝入口、人工确认 300s、CHECK 异步 60s、COMMITTING 本地阶段保护、正式基准/双机/断电/Windows/NFC/K06/M0 复核仍 NOT_RUN。**

## 变更文件

- `crates/asend-core/src/transfer/receive.rs`：清单条数不匹配发送 `REJECT(code="INVALID_MANIFEST")`；清单摘要/总字节不匹配发送 `REJECT(code="MANIFEST_MISMATCH")`；均在 create_offer 前发送并返回原错误。
- `crates/asend-core/tests/m0_4_file_timeouts.rs`：新增 `receiver_rejects_manifest_digest_mismatch_with_reject_frame`（先红灯），校验 REJECT 帧内容与任务 Unknown；测试初稿误用正确 manifest_id 导致等待 D 超时，已改为 OFFER 声明错误 manifest_id。

## 验证结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 101 通过（新增 1 测试） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 50 passed, 0 failed |

## 未测项与已知限制

- 仅覆盖 MANIFEST 条数与摘要/总字节校验失败；ManifestEntry::new / FileManifest::build 的其他 InvalidManifest 错误仍未发送 REJECT。
- 未实现通用可配置策略拒绝入口（例如用户拒绝、配额/空间策略拒绝）；REJECT code 仅有 INVALID_MANIFEST/MANIFEST_MISMATCH 两种。
- REJECT 发送失败直接返回发送错误，替代原校验错误。
- 未实现 CHECK 异步 60s、COMMITTING 本地阶段保护。
- 正式基准/双机/断电/Windows/NFC/K06/M0 复核 NOT_RUN。
- 回退：还原 receive 与测试改动，删除新 OpenSpec 变更、本证据并还原 WORK/勾选。
