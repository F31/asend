# M0.4j 业务连接双工读写循环

- 日期：2026-12-22
- 范围：M0.4j（BusinessConnection 读写半部拆分；BusinessDuplex 读/写双任务；出站命令/定时调度泵送/压力采样；shutdown；驱动 BusinessSink 兼容）
- 工作目录：`/mnt/e/projects/asend`（Git，分支 `main`，基线 `ced306f`，本次改动未提交）
- 工具链：rustc/cargo 1.96.0；无新增依赖；无外部服务
- 边界：**DataChannel 双工、可配置/取消安全读超时、慢消费者真实 RSS/并发压测、调用方默认切换、正式基准/双机/断电/Windows/NFC/K06/M0 复核仍 NOT_RUN。**

## 变更文件

- `crates/asend-core/src/business.rs`：
  - 握手完成后以 `tokio::io::split` 拆分 TLS 流；`BusinessConnection` 内部持有 `ReadHalf` 与 `BusinessWriteHalf`，原 send/receive/attach_load/peer API 保持兼容。
  - 新增 `BusinessReadHalf`（接收与 Ping 自动 Pong，经共享写锁）、`BusinessWriteHalf`（发送与既有生命周期/额度/帧校验）；`BusinessConnection::into_split()`。
  - 读写共用 `Arc<tokio::sync::Mutex<WriteHalf>>`，仅写帧时短锁；读路径不持写锁。
- `crates/asend-core/src/driver.rs`：
  - 新增 `BusinessSink`（显式 `+ Send` future），兼容 `BusinessConnection` 与 `BusinessWriteHalf`；业务/数据泵送函数的调度器参数改为 `&TrafficScheduler`。
- `crates/asend-core/src/duplex.rs`（新，128 行）：
  - `BusinessDuplex::start` 拆分连接并启动读任务/写任务；入站有界通道（64）交付消息与错误；出站命令有界通道（64）+ oneshot 返回提交/泵送结果。
  - 写任务定时 tick 调用端点范围 `pump_business_for` 并 `sample_pressure`；外部提交到共享调度器的工作由 tick 泵出。
  - 读错误通过 stop watch 通知写任务；`shutdown().await` 停止并等待两任务；零 tick 返回 `InvalidSize`。
- `crates/asend-core/src/connection_io.rs`：调度器引用改为 `&TrafficScheduler`。
- 新增 `crates/asend-core/tests/m0_4_business_duplex.rs`；清理测试中不再需要的 `mut`；更新 `WORK.md`/OpenSpec。
- 清理：移除最初误加的 `BusinessDuplex::load` 占位（未提交、未保留死代码）与未使用的 `BusinessConnection::peer_subject`。

## 过程说明

先写双工测试运行，退出 101（缺少 `asend_core::duplex`），确认红灯；实现后测试首次运行通过。随后 clippy 报 `manual_async_fn`（保留显式 `+ Send` 约束并局部 allow 说明）及测试多余 `mut`，清理后全量通过；未放宽产品逻辑。

## 覆盖内容

- 双工并发：对端发送 PING(77)，本端经 `BusinessDuplex::send` 发送 Envelope；对端收到自动 PONG(77)、Envelope 与外部调度 PING(88)，并回 Receipt；本端入站收到 PING(77)、Receipt（message_id 匹配）与 PONG(88)。
- 定时泵送：PING(88) 直接提交共享调度器当前端点队列，未调用 send 命令，仅由写任务 tick 泵出/采样；完成后调度队列/在途/control/app/tx 额度归零，control/app 峰值 ≥1。
- shutdown：停止并等待读写任务；服务器任务正常退出。
- 回归：既有 BusinessConnection 顺序 API、配对/业务、文件 scheduled、群组调度、发现/存储等 68 个测试全部通过。

## 命令与结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 68 通过（新增 m0_4_business_duplex 1） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 22 passed, 0 failed |

## 未测项与已知限制

- 读超时仍沿用 `HANDSHAKE_STEP_TIMEOUT`（10 秒）；长于 10 秒无入站帧会结束读任务，未提供可配置/取消安全读超时。
- 仅业务连接双工；DataChannel 仍为单所有者发送/接收，未做 D 双工。
- 写锁使自动 Pong 与业务发送串行；大帧写入期间 Pong 可能等待；未测高并发/慢消费者真实 RSS 与内存上界，通道满时背压会向上游阻塞。
- 写任务命令错误仅返回首个 pump 结果；`sent==0` 统一报 Busy；未做失败注入/部分跳过专项测试；零 tick 拒绝与 Drop 路径未单独测试。
- 未做调用方默认切换、每端点独立额度队列/DRR 借用、DataChannel 双工、正式 10 GB/10000/3 轮基准、双机/断电/Windows/NFC/K06/独立实现/M0 复核；NOT_RUN。
- 回退：恢复 business 单流实现、移除 duplex/测试、还原 driver/connection_io/OpenSpec/WORK 并删除本证据。

## 后续补记（2026-12-22 M0.4p）

业务连接读已升级为帧缓冲+可配置读超时（默认 30s，握手仍 10s），超时保留缓冲并可继续接收；原“固定 10 秒读超时且非帧级可恢复”限制已由 `m0-4-business-timeout` 改进，但仍非无限空闲保活。
