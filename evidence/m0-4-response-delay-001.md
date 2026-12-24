# M0.4ag 应答随机延迟 0～400ms

- 日期：2026-12-22
- 范围：P03/K13 DiscoveryResponder 获准后随机延迟 0～400ms 再发 Response
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 工具链：rustc/cargo 1.96.0；无新增依赖；无外部服务
- 边界：**旧自由函数 `respond_once` 仍未接入限流/去重/延迟；随机抖动生成与平台生命周期信号、实际 UDP 循环驱动、mDNS、正式基准/双机/断电/Windows/NFC/K06/M0 复核仍 NOT_RUN。**

## 变更文件

- `crates/asend-core/src/discovery.rs`：新增 `response_delay(seed)`（`seed % 401` ms）；`DiscoveryResponder::respond_once` 对获准应答读取 getrandom 2 字节并在发送前 sleep 对应延迟；拒绝/去重直接返回 false。
- `crates/asend-core/tests/m0_2_discovery_group.rs`：新增 `discovery_response_delay_bounds` 与 `discovery_responder_responds_once_with_bounded_delay`（先红灯）。

## 验证结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 96 通过（新增 2 测试） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 45 passed, 0 failed |

## 未测项与已知限制

- 测试仅覆盖种子边界映射和单次本机 UDP 收到响应（1 秒超时）；未验证实测延迟分布/上限下的高负载表现。
- 旧自由函数 `respond_once` 仍无限流/去重/延迟；仅 `DiscoveryResponder::respond_once` 生效。
- 未实现主动发现 30s+0～5s 随机抖动、平台息屏/后台/低电量信号、UDP 循环驱动、mDNS。
- getrandom 读取失败时不应答并返回 Io 错误。
- 正式基准/双机/断电/Windows/NFC/K06/M0 复核 NOT_RUN。
- 回退：还原 discovery 与测试改动，删除新 OpenSpec 变更、本证据并还原 WORK/勾选。
