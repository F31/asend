# M0.4m DataChannel 写超时部分帧保留与重试恢复

- 日期：2026-12-22
- 范围：M0.4m（DataWriteHalf pending 帧/偏移；分块可续写；同帧重试去重；不同帧先 flush；has_pending_write/flush_pending）
- 工作目录：`/mnt/e/projects/asend`（Git，分支 `main`，基线 `ced306f`，本次改动未提交）
- 工具链：rustc/cargo 1.96.0；无新增依赖；无外部服务
- 边界：**外层取消安全/连接错误策略、外部队列写重试、慢消费者真实 RSS/背压、默认调用方切换、正式基准/双机/断电/Windows/NFC/K06/M0 复核仍 NOT_RUN。**

## 变更文件

- `crates/asend-core/src/data.rs`：
  - `DataWriteHalf` 增加 `pending: Option<Vec<u8>>` 与 `pending_offset: usize`。
  - 写路径改为分块 `write` 循环：每次返回字节推进偏移；超时/错误/零写返回错误并保留 pending 与偏移；完成后清空。
  - `send` 先编码与做生命周期/撤权/Tx 槽检查；若 pending 与新帧完全相同则续写剩余字节（同帧重试不重复发）；若不同则先完成旧 pending；新帧补齐后正常继续。
  - 新增 `has_pending_write`/`flush_pending`（读半部不受影响）；`DataChannel` 委托同名方法。
- 扩展 `crates/asend-core/tests/m0_4_data_duplex.rs`：新增写超时重试测试。
- 更新 `WORK.md` 与 OpenSpec。

## 过程说明

先添加写超时恢复测试，退出 101（缺少 `has_pending_write`），确认红灯；实现后首轮编译错误为临时变量遮蔽偏移指针，修正变量名后通过。测试连续运行 3 次均通过（1ms 超时下 4 MiB−128 字节 BLOCK 稳定触发部分写入）。

## 覆盖内容

- 大帧超时与同帧重试：4 MiB−128 字节 BLOCK 在 1ms 写超时下返回 `Io("write timeout")` 且 `has_pending_write=true`；提高超时后以同一 BLOCK 重试成功、pending 清空；随后发送小 BLOCK 正常；对端按序收到大帧一次与小帧一次（无重复）。
- 显式 flush：第二个大 BLOCK 再次短超时后调用 `flush_pending()` 成功补齐；随后发送第二个小 BLOCK；对端总共收到 4 帧且内容/顺序一致。
- 回归：全文 73 个测试通过（DataChannel 读超时恢复/部分帧/双工、Business 双工、调度、文件、群组等）。

## 命令与结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 73 通过（m0_4_data_duplex 5） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 25 passed, 0 failed |

## 未测项与已知限制

- 写超时仅保证“调用返回错误后可显式 flush/重试同帧”；若调用方直接丢弃 DataWriteHalf 或外部 future 取消发生在 `write` 内，底层部分写入与偏移一致性依赖 Tokio `write` 语义，未测强制取消。
- `pending` 帧字节（最多一帧）在超时后保留于内存，但首个发送的额度 guard 已释放；未将该缓存计入 Tx 槽预算。
- 同帧去重按完整编码字节比较；不同帧会先自动 flush 旧帧（未单独测试不同帧自动 flush 路径，测试覆盖显式 flush 与同帧重试）。写入返回 IO 错误后仍保留 pending，未定义连接关闭/重建策略。
- 未做慢消费者真实 RSS/背压、多发送者并发、默认调用方切换、每端点额度队列/DRR 借用、正式 10 GB/10000/3 轮基准、双机/断电/Windows/NFC/K06/独立实现/M0 复核；NOT_RUN。
- 回退：恢复 data 写路径为单次 write_all、移除 pending API/新测试，还原 OpenSpec/WORK 并删除本证据。

## 后续补记（2026-12-22 M0.4n）

大文件测试暴露 DataWriteHalf 在字节写入完成后未调用 TLS `flush`，最后帧可能留在 rustls 写缓冲并因立即关闭连接而丢失；已在 `write_resumable` 完成字节写入后执行带超时 `flush`，超时/错误时保留 pending 且 offset=len，使同帧重试只重试 flush 不重复写帧。M0.4m 测试仍全部通过。
