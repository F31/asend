# M0.4ay 后台 CHECK 校验与控制面并发

- 日期：2026-12-22
- 范围：DATA_END 后 spawn_blocking 计算摘要，CHECK 期间响应 STATUS/CANCEL 与超时
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 工具链：rustc/cargo 1.96.0；无新增依赖；无外部服务
- 边界：**后台读盘任务无法真正中断（超时/CANCEL 仅丢弃结果）；CHECK 期间 RESUME、COMMITTING 阶段超时保护、正式基准/双机/断电/Windows/NFC/K06/M0 复核仍 NOT_RUN。**

## 变更文件

- `crates/asend-core/src/files.rs`：新增 `staged_final_digest(root, manifest)`；FileManager 暴露 `root`，新增 `timeout_check` 与 `complete_check_with_digest`；现有 complete_check/data_end 复用摘要函数。
- `crates/asend-core/src/transfer/receive.rs`：CHECK 使用 spawn_blocking + tokio::select 同时等待计算、check 超时、STATUS、CANCEL；超时暂停并发送 STATE/CheckTimeout；计算完成走 complete_check_with_digest 后发 DATA_READY；CANCEL 取消并返回。
- 验证测试：既有 `check_stage_timeout_pauses_and_valid_check_computes_digest` 与全量文件传输回归覆盖新路径。

## 验证结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 109 通过 |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 62 passed, 0 failed |

## 未测项与已知限制

- spawn_blocking 无法被取消；超时/收到 CANCEL 时后台任务继续读盘直到结束，结果被丢弃；未测后台线程占用/长文件资源。
- 未新增网络级 CHECK 超时或 CANCEL during CHECK 的专项测试；依赖 FileManager 超时测试与全量传输回归。
- CHECK 期间不处理 RESUME（仍返回 InvalidState），未做恢复并发。
- COMMITTING 阶段超时保护/读盘取消未实现。
- 新增 check_started_ms 列无旧库迁移。
- 正式基准/双机/断电/Windows/NFC/K06/M0 复核 NOT_RUN。
- 回退：还原 files/receive 改动，删除新 OpenSpec 变更、本证据并还原 WORK/勾选。
