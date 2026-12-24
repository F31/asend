# M0.4l DataChannel 双工任务封装

- 日期：2026-12-22
- 范围：M0.4l（DataSink 兼容 DataChannel/DataWriteHalf；DataDuplex 读写任务、命令通道、定时端点泵送/压力采样、shutdown）
- 工作目录：`/mnt/e/projects/asend`（Git，分支 `main`，基线 `ced306f`，本次改动未提交）
- 工具链：rustc/cargo 1.96.0；无新增依赖；无外部服务
- 边界：**写超时部分帧恢复、FileManager 接收逻辑整合、慢消费者 RSS/压测、默认调用方切换、正式基准/双机/断电/Windows/NFC/K06/M0 复核仍 NOT_RUN。**

## 变更文件

- `crates/asend-core/src/driver.rs`：新增 `DataSink`（显式 `+ Send` future），兼容 `DataChannel` 与 `DataWriteHalf`；`pump_data_once/for` 泛型化。
- `crates/asend-core/src/duplex.rs`：新增 `DataDuplex`：
  - 复用 BusinessDuplex 模式：读任务经有界通道交付入站消息/错误；写任务处理出站命令（有界通道+oneshot），提交 `submit_classified_message` 后端点范围泵送，`sent==0` 报 Busy。
  - 写任务定时 tick 调用 `pump_data_for` 与 `sample_pressure`，可泵送外部直接提交到共享调度器的数据项；读错误/停止通过 watch 终止写任务；`shutdown().await` 等待两任务退出。
  - 零 tick 返回 `FileError::Load(LoadError::InvalidSize)`。
- 扩展 `crates/asend-core/tests/m0_4_data_duplex.rs`：新增 DataDuplex 并发/定时泵送测试。
- 更新 `WORK.md` 与 OpenSpec。

## 过程说明

先添加 DataDuplex 测试并运行，退出 101（缺少 `duplex::DataDuplex`），确认红灯。实现后编译期测试因异步任务 move 后使用变量失败，克隆服务端待发 BLOCK 后通过；未放宽产品逻辑。测试首次通过。

## 覆盖内容

- 外部调度 + 命令并发：向共享调度器直接提交外部 BLOCK，同时经 `DataDuplex::send` 发送命令 BLOCK；对端收到两者（顺序任意、内容一致）；本端收到对端 BLOCK；调度 data_items/in_flight/当前 tx 槽归零，峰值 tx≥1；`shutdown()` 后任务结束。
- 既有 DataChannel 半部/超时测试与全部工作区测试通过。

## 命令与结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 72 通过（m0_4_data_duplex 4） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 24 passed, 0 failed |

## 未测项与已知限制

- 写超时仍使用 `timeout(write_all)`，帧中途超时可能留下部分字节，未实现恢复（余项 1.2e）。
- `DataDuplex` 交付原始 D 帧，未与 `FileManager.receive_and_apply` 整合；调用方需自行处理 BLOCK/DATA_END。
- 调度模式要求 DataChannel 不重复 `attach_load`（由调度器统一计 Tx 槽）；未做故障注入/零 tick 专项测试/Drop 任务测试。
- 未测慢消费者真实 RSS/背压、多任务 D 公平、每端点独立额度队列/DRR 借用、默认调用方切换、正式 10 GB/10000/3 轮/P99/资源基准、双机/断电/Windows/NFC/K06/独立实现/M0 复核；NOT_RUN。
- 回退：移除 DataSink/DataDuplex 与新测试，还原 driver/duplex/OpenSpec/WORK 并删除本证据。
