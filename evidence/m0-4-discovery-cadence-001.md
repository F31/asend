# M0.4ae 主动发现节奏与停止控制

- 日期：2026-12-22
- 范围：K13/P03 主动轮询间隔下限 30 秒 + 0～5 秒抖动、停止/重启状态
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 工具链：rustc/cargo 1.96.0；无新增依赖；无外部服务
- 边界：**抖动随机数生成、平台息屏/后台/低电量信号接入、实际 UDP 循环驱动、主动探测 64 KiB 预算、应答随机 0～400ms 延迟、mDNS、正式基准/双机/断电/Windows/NFC/K06/M0 复核仍 NOT_RUN。**

## 变更文件

- `crates/asend-core/src/discovery.rs`：新增 `DiscoveryCadence`：`start/restart` 计算 `now + 30s + jitter`（jitter>5s 返回 BadField），`stop`、`on_sent`、`is_due`。
- `crates/asend-core/tests/m0_2_discovery_group.rs`：新增 `discovery_cadence_interval_jitter_and_pause`（先红灯：缺类型）。

## 验证结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 93 通过（新增 1 测试） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 43 passed, 0 failed |

## 未测项与已知限制

- 仅纯时间状态机；调用方需自行生成 0～5 秒随机抖动并传入。
- 未接入平台息屏/后台/低电量信号与实际 UDP 周期循环；`stop` 仅影响 `is_due`，不会中止已在进行的一次探测。
- 未实现每接口独立节奏、接口变化重置、主动探测每接口每分钟 16 KiB 预算、应答随机 0～400ms 延迟与 mDNS。
- 使用调用方系统时间，时钟回退可能使到期延后。
- 正式基准/双机/断电/Windows/NFC/K06/M0 复核 NOT_RUN。
- 回退：还原 discovery 与测试改动，删除新 OpenSpec 变更、本证据并还原 WORK/勾选。
