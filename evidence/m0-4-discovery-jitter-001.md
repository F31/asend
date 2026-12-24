# M0.4ai 主动发现随机抖动生成

- 日期：2026-12-22
- 范围：K13 主动轮询 0～5 秒随机抖动生成并接入 DiscoveryCadence
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 工具链：rustc/cargo 1.96.0；无新增依赖；无外部服务
- 边界：**平台息屏/后台/低电量生命周期信号接入、实际 UDP 周期循环驱动、mDNS、正式基准/双机/断电/Windows/NFC/K06/M0 复核仍 NOT_RUN。**

## 变更文件

- `crates/asend-core/src/discovery.rs`：新增 `random_jitter(seed)=seed%5001ms`、`draw_jitter`（getrandom 2 字节）；`DiscoveryCadence` 增加 `start_random`、`restart_random`、`on_sent_random`。
- `crates/asend-core/tests/m0_2_discovery_group.rs`：新增 `discovery_random_jitter_bounds_and_random_cadence`（先红灯）。

## 验证结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 98 通过（新增 1 测试） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 47 passed, 0 failed |

## 未测项与已知限制

- 随机性基于 getrandom 低 16 位取模 5001，未做分布均匀性统计测试。
- 未接入息屏/后台/低电量停止信号与实际 UDP 周期循环，调用方需驱动 cadence。
- 未实现 mDNS。
- 时钟回退时 start/restart 以调用方 now 计算，仍会照常设到期。
- 正式基准/双机/断电/Windows/NFC/K06/M0 复核 NOT_RUN。
- 回退：还原 discovery 与测试改动，删除新 OpenSpec 变更、本证据并还原 WORK/勾选。
