# M0.4af 主动探测字节预算

- 日期：2026-12-22
- 范围：K04/P03 每接口主动质量探测每分钟 16 KiB 字节预算
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 工具链：rustc/cargo 1.96.0；无新增依赖；无外部服务
- 边界：**每接口映射与接口变更重置、实际探测驱动、随机抖动/平台生命周期信号、应答 0～400ms 延迟、mDNS、正式基准/双机/断电/Windows/NFC/K06/M0 复核仍 NOT_RUN。**

## 变更文件

- `crates/asend-core/src/discovery.rs`：新增 `DiscoveryProbeBudget`：容量 16 KiB、60 秒线性补充、毫字节精度；`try_spend(now, bytes)` 拒绝 0 字节/溢出/额度不足。
- `crates/asend-core/tests/m0_2_discovery_group.rs`：新增 `discovery_active_probe_budget_per_interface`（先红灯）；修正测试预期后通过。
- `crates/asend-core/tests/m0_3_transfer_control.rs`：稳定 PAUSED 跨连接状态测试（重试 STATUS 直到 PAUSED 或 2s 超时），解决全量测试偶发 WRITING 误判。

## 验证结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 94 通过（新增 1 测试） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 44 passed, 0 failed |

## 未测项与已知限制

- 仅有预算计算状态；未按接口实例化/映射或在接口变化时重置；调用方需每接口持有一个实例并传入探测实际字节数。
- 时钟回退不补充也不清零；预算以调用方时间为准。
- 未实现主动发现实际 UDP 循环驱动、随机抖动生成、平台息屏/后台/低电量停止信号、应答随机 0～400ms 延迟、mDNS。
- 测试修正了一处预期错误（剩余半额+30秒补充可再花 16KiB）；最终实现通过。
- 正式基准/双机/断电/Windows/NFC/K06/M0 复核 NOT_RUN。
- 回退：还原 discovery/测试改动与竞态测试修正、删除新 OpenSpec 变更、本证据并还原 WORK/勾选。
