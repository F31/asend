# M0.4aq 慢消费者网络背压无丢失

- 日期：2026-12-22
- 范围：1.5b 慢消费者场景下有界 inbox + TLS/TCP 背压且恢复后不丢失/不乱序
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 工具链：rustc/cargo 1.96.0；无新增依赖；无外部服务
- 边界：**独立周期 RSS 采样、10 分钟稳态、真实慢磁盘/跨机背压、双机/断电/Windows/NFC/K06/独立实现/M0 复核仍 NOT_RUN。**

## 变更文件

- `crates/asend-core/tests/m0_4_data_duplex.rs`：新增 `slow_consumer_backpressure_preserves_all_blocks`；服务端发送 200×64 KiB 块，客户端 100ms 不消费，断言发送未完成，再逐块接收并校验首尾/序号/填充；另稳定既有 `data_write_timeout_retries_same_frame_without_duplicate`：20ms 超时 + 服务端分阶段 100ms 延迟读，消除 1ms 超时在快机器直接写成功的偶发失败。产品代码无改动。

## 验证结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 105 通过（新增 1 测试） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 54 passed, 0 failed |

## 未测项与已知限制

- 测试依赖 100ms 暂停后服务端尚未完成；本机通过，但极端慢/快机器上需观察时序稳定性（服务端共 200×64 KiB ≈ 12.5 MiB，超过典型 socket/inbox 缓冲）。
- 未测量慢消费者期间 RSS/内存上限与队列深度，仅验证阻塞与恢复后完整交付。
- 未实现独立周期 RSS 采样、10 分钟稳态、真实慢磁盘/跨机背压。
- 正式双机/断电/Windows/NFC/K06/独立实现/M0 复核 NOT_RUN。
- 回退：移除测试与 OpenSpec 变更、本证据并还原 WORK/勾选。
