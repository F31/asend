# M0.4av group 端点键配置入口

- 日期：2026-12-22
- 范围：配置化 group 端点键校验入口，缺失键在调度前统一拒绝
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 工具链：rustc/cargo 1.96.0；无新增依赖；无外部服务
- 边界：**调用方默认切换到 scheduled API、端点键持久化/轮换、并发群分发、正式基准/双机/断电/Windows/NFC/K06/M0 复核仍 NOT_RUN。**

## 变更文件

- `crates/asend-core/src/group.rs`：新增 `GroupEndpointKeys`（insert/get/validate_for/From<HashMap>）；`dispatch_fixed_group_scheduled` 改接收 `&GroupEndpointKeys`，发送前 `validate_for`。
- `crates/asend-core/tests/m0_2_discovery_group.rs`：更新调用；新增 `group_endpoint_keys_config_validates_entries_and_members`（先红灯，修正 sender 选择后通过）。

## 验证结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 107 通过（新增 1 测试） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 59 passed, 0 failed |

## 未测项与已知限制

- 仅提供配置入口；默认调用方仍使用直发 API，scheduled 切换未实现。
- `From<HashMap>` 可绕过单条 insert 的零值校验；发送前仅校验完整性，不校验零值键。
- 端点键未持久化/轮换，缺失时返回 MissingEndpointKey 且不投递（既有测试覆盖）。
- 未实现并发群分发（backlog 2.6）；调用方默认切换（1.6d2）未实现。
- 正式基准/双机/断电/Windows/NFC/K06/M0 复核 NOT_RUN。
- 回退：还原 group 与测试改动，删除新 OpenSpec 变更、本证据并还原 WORK/勾选。
