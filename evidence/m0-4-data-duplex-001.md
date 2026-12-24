# M0.4k DataChannel 双工拆分与可配置读超时

- 日期：2026-12-22
- 范围：M0.4k（DataChannel 拆分为 DataReadHalf/DataWriteHalf；原 API 兼容；可配置读/写超时；帧缓冲式可恢复读超时）
- 工作目录：`/mnt/e/projects/asend`（Git，分支 `main`，基线 `ced306f`，本次改动未提交）
- 工具链：rustc/cargo 1.96.0；无新增依赖；无外部服务
- 边界：**写超时中断后的帧恢复、DataDuplex 高层任务封装、慢消费者真实 RSS/背压压测、调用方默认切换、正式基准/双机/断电/Windows/NFC/K06/M0 复核仍 NOT_RUN。**

## 变更文件

- `crates/asend-core/src/data.rs`（396 行）：
  - 握手/TLS 建立后拆分 TLS 流；`DataChannel` 内部持有 `DataReadHalf`/`DataWriteHalf`，新增 `into_split()`。
  - `DataReadHalf` 持有帧缓冲，循环解析完整帧；未完整时以 `read` 分块追加；超时只返回 `Io("read timeout")` 且保留已读字节，后续 receive 可继续恢复；校验 4 字节长度在 1..=MAX_DATA_FRAME 内。
  - 原 `receive`/`receive_open`/`receive_and_apply` 迁移到读半部并由 `DataChannel` 委托；发送/`send_block`/`send_open`/`send_data_end` 迁移到写半部并委托。
  - 默认超时常量 `DEFAULT_DATA_TIMEOUT=30s`；新增 `DataChannel::set_read_timeout`/`set_write_timeout` 与半部 `set_timeout`。写路径 `write_all` 超时行为保持原语义（未声称中断后可恢复）。
- 新增 `crates/asend-core/tests/m0_4_data_duplex.rs`（3 测试）；更新 `WORK.md`/OpenSpec。

## 过程说明

先写 DataChannel 拆分/超时测试，退出 101（缺少 `into_split`、`set_read_timeout`），确认红灯；实现后首轮 `data_read_timeout_is_configurable_and_recovers` 因测试时序（第二次 30ms 超时早于 80ms 后发送）失败，调整超时/发送时序后通过。部分帧恢复测试首版因无同步信号在 current-thread 调度下竞态导致第一次已收完整帧；加入读前 oneshot 同步与 10ms 发包偏移后验证 2 字节前缀超时后与剩余字节拼接成功，产品代码未放宽。未发现需要放宽协议/校验的情况。

## 覆盖内容

- 可配置读超时与恢复：服务端设置 50ms 读超时；空闲 50ms 后第一次 receive 得到 `Io("read timeout")`；客户端随后发送 BLOCK，第二次 receive 成功。
- 帧级取消安全：客户端手工写 BLOCK 帧前 2 字节并 flush，服务端 80ms 超时返回错误（已读 2 字节保留在缓冲）；客户端 120ms 后补发剩余帧字节，服务端第二次 receive 解码得到完整 BLOCK 且内容一致。
- 双工拆分：两端 `into_split` 后同时发送各自 BLOCK 与接收对端 BLOCK，双向内容一致；`tokio::join!` 并发读写。
- 回归：原有 DataChannel 文件控制/数据/文件 scheduled/加载插槽等 71 个测试全部通过。

## 命令与结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 71 通过（新增 m0_4_data_duplex 3） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 23 passed, 0 failed |

## 未测项与已知限制

- 写超时使用 `timeout(write_all)`；若在帧中途中止可能留下部分写入，未实现恢复/缓冲状态，未声称取消安全（余项 1.2d）。
- 未封装 DataDuplex 高层任务（调用方需自行将读/写半部放入任务）；未做慢消费者真实 RSS/背压压测。
- 读缓冲仅按合法长度限制上界，未覆盖恶意超长/截断流/ EOF 后重试等错误矩阵；未测试零超时或系统时钟行为。
- 未做调用方默认切换、每端点独立额度队列/DRR 借用、可配置业务连接读超时、正式 10 GB/10000/3 轮/P99/资源基准、双机/断电/Windows/NFC/K06/独立实现/M0 复核；NOT_RUN。
- 回退：恢复 data 单流实现、移除新测试、还原 OpenSpec/WORK 勾选并删除本证据。
