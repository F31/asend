# M0.4ax COMMITTING 本地阶段保护验证

- 日期：2026-12-22
- 范围：验证 COMMITTING INTENT→PUBLISHED→SAVED 阶段不可跳过、finish 幂等、Saved 后不回退
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 工具链：rustc/cargo 1.96.0；无新增依赖；无外部服务
- 边界：**COMMITTING 超时未实现（同步本地阶段）；后台异步 CHECK/校验期间控制面并发、正式基准/双机/断电/Windows/NFC/K06/M0 复核仍 NOT_RUN。**

## 变更文件

- `crates/asend-core/tests/m0_3_files.rs`：新增 `committing_local_phase_guards_skip_and_idempotent_finish`；产品代码无改动。
- `crates/asend-core/tests/m0_4_file_ticket.rs`：稳定 WRITING 跨连接状态断言（2秒重试 STATUS），解决全量测试偶发 ARMED 误判。

## 验证结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 109 通过（新增 1 测试） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 61 passed, 0 failed |

## 未测项与已知限制

- 仅验证现有同步阶段状态机；未实现 COMMITTING 超时计时/中断，也未异步化本地提交。
- 跨进程崩溃恢复已有 M0.3 recover 测试覆盖，但无真实断电注入。
- 未实现后台异步 CHECK、CHECK 期间并发 STATUS/CANCEL、COMMITTING 超时。
- 正式基准/双机/断电/Windows/NFC/K06/M0 复核 NOT_RUN。
- 回退：移除新测试与竞态修正，删除新 OpenSpec 变更、本证据并还原 WORK/勾选。
