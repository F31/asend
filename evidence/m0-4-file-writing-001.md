# M0.4r 文件写入阶段并发 STATUS/CANCEL

- 日期：2026-12-22
- 范围：M0.4r（WRITING 数据接收循环并发 select 控制通道；STATUS 回复继续读数据；CANCEL 落库 CANCELLED 回 STATE 后结束）
- 工作目录：`/mnt/e/projects/asend`（Git，分支 `main`，基线 `ced306f`，本次改动未提交）
- 工具链：rustc/cargo 1.96.0；无新增依赖；无外部服务
- 边界：**CHECK/READY 状态机 60s 超时、MANIFEST 30s 超时、错误帧/REJECT 发送、RESUME 重放/并发 BUSY、正式基准/双机/断电/Windows/NFC/K06/M0 复核仍 NOT_RUN。**

## 变更文件

- `crates/asend-core/src/transfer/receive.rs`：WRITING 数据循环改为 `select!`（数据分支优先）：
  - D 帧接收/写盘完成时按原逻辑处理 Block/End/错误暂停；
  - 控制 branch 收到匹配 transfer_id 的 STATUS 时 `reply_status` 后继续数据读取（数据接收 future 可安全重建，DataReadHalf 缓冲保留已读字节）；
  - 收到匹配 CANCEL 时 `mgr.cancel`、发送 `STATE(CANCELLED)` 并返回 `InvalidState`；
  - 其他控制帧返回 `InvalidState`。
- 新增 `crates/asend-core/tests/m0_4_file_writing.rs`；更新 `WORK.md` 与 OpenSpec。

## 过程说明

先新增写入中 STATUS/CANCEL 测试运行：失败于发送 SEND STATUS 后 500ms 读超时（`Io("read timeout")`），确认行为红灯后实现 select。首轮实现测试断言状态大小写错误（写了 "Writing" 而协议为 "WRITING"），修正测试为协议枚举大写后通过；连续运行 3 次稳定。未放宽产品逻辑。

## 覆盖内容

- 写入中：
  - 发送 Offer/Manifest 收到 ACCEPT；连接 D，发送 OPEN 与首个 4096 字节 BLOCK；
  - 控制通道发送 STATUS 收到 `State(WRITING, epoch=1)`，数据连接保持；
  - 控制通道发送 CANCEL 收到 `State(CANCELLED, epoch=1)`；接收任务返回 `Err(InvalidState)`；存储状态 `Cancelled`。
- 回归：数据断开后 PAUSED/RESUME、等待 D 时 STATUS/CANCEL、正常文件传输与全部 77 个测试通过。

## 命令与结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 77 通过（新增 m0_4_file_writing 1） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 30 passed, 0 failed |

## 未测项与已知限制

- 数据分支优先：若控制帧与完整数据块同时到达，先处理数据块再处理控制帧；可能在块写盘后才响应 CANCEL/STATUS（符合先处理已到达数据语义，未做优先级反转配置）。
- CHECK/READY/COMMITTING 的 60s 超时器与控制处理未补系统测试；MANIFEST 页 30s 超时与人工确认 300s 未实现；错误帧/REJECT 发送未实现。
- 未实现 WRITING 无进展 60s 暂停；RESUME 并发 BUSY/同 resume_id 重放/票据三次失败关闭 D 未实现。
- 收到 CANCEL 时未显式关闭/失效已打开的 D 连接（直接 drop 数据对象随函数返回关闭），未做 D 挂起连接清理专项验证。
- 正式 10 GB/10000/3 轮/双机/断电/Windows/NFC/K06/独立实现/M0 复核 NOT_RUN。
- 回退：还原 receive.rs WRITING 循环、移除新测试/勾选并删除本证据。
