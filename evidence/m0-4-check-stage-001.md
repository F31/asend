# M0.4aw CHECK 阶段超时与接收拆分

- 日期：2026-12-22
- 范围：DATA_END 后 CHECK 开始/完成状态机、60s 默认超时、接收 deferred-end 拆分
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 工具链：rustc/cargo 1.96.0；无新增依赖；无外部服务
- 边界：**摘要计算仍同步执行，未做后台线程/CHECK 期间控制面并发；COMMITTING 本地阶段超时保护、正式基准/双机/断电/Windows/NFC/K06/M0 复核仍 NOT_RUN。**

## 变更文件

- `crates/asend-core/src/files.rs`：transfers 增加 `check_started_ms`；新增 `begin_check(key, epoch, now_ms)`、`complete_check(key, now_ms, timeout)`；`FileError::CheckTimeout`；`data_end` 复用 begin/complete(60s)；计算前后检查超时。测试初稿块大小错误已修正。
- `crates/asend-core/src/transfer/common.rs`：`TransferTimeouts` 增加 `check`（默认 60s）。
- `crates/asend-core/src/data.rs`：DataReadHalf/DataChannel 增加 `receive_and_apply_deferred_end`，旧 `receive_and_apply` 保持同步调用 data_end。
- `crates/asend-core/src/transfer/receive.rs`：DATA_END 只标记完成并丢弃 D，之后执行 begin_check/complete_check(timeouts.check)，失败发送 STATE reason；成功后发 DATA_READY。
- `crates/asend-core/tests/m0_3_files.rs`：新增 `check_stage_timeout_pauses_and_valid_check_computes_digest`（先红灯）；更新 `tests/m0_4_file_timeouts.rs` 超时结构字面量。

## 验证结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 108 通过（新增 1 测试） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 60 passed, 0 failed |

## 未测项与已知限制

- CHECK 摘要仍同步在接收任务内计算；超时只能在计算前后检查，无法中断正在进行的文件读取/哈希；未实现后台线程化与 CHECK 期间并发处理 STATUS/CANCEL。
- 网络级未新增 CHECK 超时测试（只验证 FileManager 超时与既有完整传输回归）；超时网络分支通过 STATE reason 返回但未单独模拟。
- 新增 `check_started_ms` 列通过建表定义；未实现旧数据库迁移。
- `data_end` 兼容路径使用系统时间与固定 60s；新接收入口使用 `TransferTimeouts.check`（默认 60s）。
- COMMITTING 本地阶段超时保护未实现。
- 正式基准/双机/断电/Windows/NFC/K06/M0 复核 NOT_RUN。
- 回退：还原 files/data/receive/common 与测试改动，删除新 OpenSpec 变更、本证据并还原 WORK/勾选。
