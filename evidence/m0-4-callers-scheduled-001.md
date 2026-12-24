# M0.4bn 调用方默认切换 scheduled API

- 日期：2026-12-22
- 范围：backlog 1.6d2，仓库内文件/群组调用方切换 scheduled API
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 工具链：rustc/cargo 1.96.0；无新增依赖；无外部服务
- 边界：**直发 API 未删除（保留兼容）；无生产 CLI 业务流程调用；正式基准/双机/断电/Windows/NFC/K06/M0 复核仍 NOT_RUN。**

## 变更文件

- `crates/asend-core/tests/m0_2_discovery_group.rs`：群组并发测试改 `dispatch_fixed_group_scheduled` + `GroupEndpointKeys`（[0x71;16]/[0x72;16]）。
- `crates/asend-core/tests/m0_3_transfer_control.rs`：3 个接收、发送与恢复调用改 scheduled 接口（scheduler/endpoint/target 显式输入）。
- `crates/asend-core/tests/m0_4_file_timeouts.rs`：超时/策略/确认/Rx 负载等全部文件测试调用改 scheduled 变体；发送 endpoint [1;16]/target receiver_subj，接收 [2;16]/sender_subj；清理未用直发导入。

## 验证结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 129 通过（调用方迁移，无新增测试） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过（移除未用导入后复验） |
| `openspec validate --all --strict --no-interactive` | 0 | 77 passed, 0 failed |
| 仓库内直发调用扫描 | — | tests/bench/cli 无 `send/resume/receive_file_transfer*` 直发调用；`dispatch_fixed_group(` 仅定义处 |

## 未测项与已知限制

- 仅迁移测试/bench 调用方；尚无生产 CLI/业务流程调用者，未来接线需遵守 scheduled 默认。
- 直发公开 API 仍保留，外部调用方仍可显式选择直发（兼容设计）。
- 没有新增行为测试；通过既有 scheduled 路径回归验证。
- 正式基准、双机、断电、Windows/NFC/K06、M0 复核 NOT_RUN。
- 回退：还原三个测试文件，删除本变更/证据并还原 `WORK.md` 与 backlog 勾选。
