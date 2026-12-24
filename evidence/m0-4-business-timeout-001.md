# M0.4p 业务连接帧缓冲读与可配置超时

- 日期：2026-12-22
- 范围：M0.4p（BusinessReadHalf 帧缓冲/可配置读超时/超时后恢复；BusinessConnection 组合读半部；默认读超时 30s，握手仍 10s）
- 工作目录：`/mnt/e/projects/asend`（Git，分支 `main`，基线 `ced306f`，本次改动未提交）
- 工具链：rustc/cargo 1.96.0；无新增依赖；无外部服务
- 边界：**文件控制状态机 30s/60s 超时器与并发 CANCEL/STATUS 选择、无限空闲保活、业务写超时恢复、慢消费者 RSS、正式基准/双机/断电/Windows/NFC/K06/M0 复核仍 NOT_RUN。**

## 变更文件

- `crates/asend-core/src/business.rs`：
  - 新增 `DEFAULT_BUSINESS_READ_TIMEOUT=30s` 与 8 KiB 读块；`BusinessReadHalf` 持有帧缓冲与可配置 `timeout`。
  - `BusinessReadHalf::receive` 循环先从缓冲解析 4 字节长度前缀与完整帧，否则用带超时的 `read` 分块追加；超时返回 `Io("read timeout")` 且保留已读字节；校验零长度/超协商 max_control；Ping 自动 Pong 经共享写锁发送。
  - `BusinessConnection` 改为组合 `BusinessReadHalf`/`BusinessWriteHalf`，新增 `set_read_timeout`；原 send/receive/peer/attach_load/into_split API 兼容；握手阶段仍使用 `HANDSHAKE_STEP_TIMEOUT=10s` 与原 read_frame/write_frame。
  - 移除旧的非缓冲 `receive_from_reader` 路径。
- 新增 `crates/asend-core/tests/m0_4_business_timeout.rs`；更新 `WORK.md`、`m0-4-business-duplex-001.md` 补记与 OpenSpec。

## 过程说明

先新增业务读超时测试并运行，退出 101（缺少 `BusinessConnection::set_read_timeout`），确认红灯；实现后测试首次通过。全量测试与 clippy/fmt 通过；未放宽协议或额度逻辑。

## 覆盖内容

- 可配置读超时与恢复：服务端读超时设 60ms，空闲 60ms 第一次 `receive` 返回含 timeout 的错误；客户端 90ms 后发送 Ping(9)；服务端第二次 `receive` 收到 Ping 并自动回 Pong；客户端收到 Pong(9)。
- 默认值：连接读超时 30s；握手步骤仍 10s。
- 回归：原有业务握手/配对/业务会话/文件 scheduled/群组/双工/负载等 75 个测试全部通过。

## 命令与结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 75 通过（新增 m0_4_business_timeout 1） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 28 passed, 0 failed |

## 未测项与已知限制

- 帧级部分读保留（如 2 字节前缀超时后补全）未针对业务连接单独做原始 TLS 测试；实现与已验证的 DataReadHalf 缓冲读模型一致，默认/配置超时与空闲后恢复已测。
- 仅读超时可配置/可恢复；业务写路径仍为带超时 `write_all`，写超时中断后的帧恢复未做；未实现无限空闲保活或心跳策略。
- 文件控制面等待 MANIFEST 30s/人工确认 300s/CHECK 60s/READY 60s 等状态机超时器尚未接入；`receive_file_transfer` 仍未用 select 处理等待 D 时并发 CANCEL/STATUS。
- 未做慢消费者 RSS/背压、每端点独立额度队列/DRR 借用、正式基准/双机/断电/Windows/NFC/K06/独立实现/M0 复核；NOT_RUN。
- 回退：恢复 business 单流/旧 receive_from_reader、移除 set_read_timeout 与新测试，还原 OpenSpec/WORK 并删除本证据。
