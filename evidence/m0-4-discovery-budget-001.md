# M0.4ad 发现应答令牌桶与去重

- 日期：2026-12-22
- 范围：K13/P03 发现响应方每接口令牌桶 8/s 突发 16、同来源+probe_id 5 秒去重
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 工具链：rustc/cargo 1.96.0；无新增依赖；无外部服务
- 边界：**现有自由函数 `respond_once` 未强制改用新限流入口；随机 0～400ms 延迟、多接口独立桶、主动发现 30s/64KiB 主动探测预算、mDNS、正式基准/双机/断电/Windows/NFC/K06/M0 复核仍 NOT_RUN。**

## 变更文件

- `crates/asend-core/src/discovery.rs`：新增 `DiscoveryResponder`：构造校验、`refill`（毫秒令牌补充 8/s 上限 16000）、`prune_seen`（5秒）、`response_for`（先判重再扣令牌）、异步 `respond_once`。
- `crates/asend-core/tests/m0_2_discovery_group.rs`：新增 `discovery_responder_rate_limit_and_dedup`（先红灯：缺类型）。

## 验证结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 92 通过（新增 1 测试） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 42 passed, 0 failed |

## 未测项与已知限制

- 原有 `respond_once` 自由函数仍是无限流无状态立即应答；只有调用方改用 `DiscoveryResponder` 才应用预算。
- 只实现单 socket 单桶；未按接口分别建桶，也未处理接口变化重置。
- 未实现随机 0～400ms 延迟；未实现主动发现每接口 30 秒节奏、0～5 秒抖动、probe 缓存刷新、64 KiB 主动探测预算与 mDNS。
- 令牌补充基于调用方传入的 SystemTime；时钟回退不补充也不重置；未做压力/多线程并发测试。
- 正式基准/双机/断电/Windows/NFC/K06/M0 复核 NOT_RUN。
- 回退：还原 discovery 与测试改动，删除新 OpenSpec 变更、本证据并还原 WORK/勾选。
