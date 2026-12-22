# M0.3 文件帧与数据通道接入

- 日期：2026-12-22
- 范围：M0.3b（Frame 20～34 文件控制/数据帧严格编解码、`asend-data/1` D 通道 TLS 会话、票据一次性消费、OPEN/BLOCK/DATA_END 接入 FileManager）
- 工作目录：`/mnt/e/projects/asend`（非 Git 仓库）
- 工具链：rustc/cargo 1.96.0；无新增依赖
- 边界：控制面编排（在 business `asend/1` 上串行完成 OFFER/MANIFEST/ACCEPT/RESUME/COMMIT/SAVED/STATUS/CANCEL）尚未端到端接入；双机/断电/Windows 仍 NOT_RUN。

## 变更文件

- 修改 `crates/asend-core/src/protocol/mod.rs`（Offer/Manifest/Entry/Accept/Reject/Open/Block/Resume/ResumeState/Commit/Saved/Cancel/Status/DataEnd/DataReady/State 结构、严格 schema、嵌套 Entry 严格解码、带限长帧编解码 `decode_frame_with_limit`/`encode_frame_with_limit`/`encode_message_with_limit`）
- 修改 `crates/asend-core/src/identity.rs`（`DATA_ALPN = asend-data/1`）
- 修改 `crates/asend-core/src/files.rs`（票据列与 `ticket`/`consume_ticket`、60 秒一次性消费、三次失败作废、accept/accept_resume 签发新票据）
- 新增 `crates/asend-core/src/data.rs`（`DataChannel`：`asend-data/1` TLS 双向连接、4 MiB+1024 帧上限、OPEN/BLOCK/DATA_END 校验与 FileManager 应用）
- 修改 `crates/asend-core/src/lib.rs`
- 新增 `crates/asend-core/tests/m0_3_files_wire.rs`
- 更新 `WORK.md` 与 OpenSpec M0.3b 变更

## 过程说明

本卡先实现协议帧与 `DataChannel` 后写测试，首次运行 2 个测试即通过，未保留“实现前失败测试”记录（流程偏差）。既有严格编解码/失败路径测试未放宽。

## 覆盖内容

- 文件帧 20～34 严格编解码：
  - Offer(20)、Manifest(21)、Accept(22)、Reject(23)、Open(24)、Block(25)、Resume(26)、ResumeState(27)、Commit(28)、Saved(29 复用 Commit)、Cancel(30)、Status(31)、DataEnd(32)/DataReady(33 复用 DataMark)、State(34) 逐条编码→帧解码→消息解码往返相等，并核对帧号。
  - Manifest 内 `entries` 为 repeated bytes，逐条按 Entry schema 递归严格解码；缺失 path/size/kind 的嵌套 Entry 被拒绝（P01 嵌套检查）。
  - 控制帧保持 65,536 字节上限；新增带限长入口供 D 通道使用（上限 4 MiB+1024）。
- `asend-data/1` 数据通道：
  - 独立 TLS 1.3 mTLS 连接，ALPN 固定 `asend-data/1`；握手/读写 30 秒超时；只允许 D 类消息（OPEN/BLOCK/DATA_END），其他消息拒绝。
  - OPEN 首帧规则：`receive_open` 要求首帧为 Open，核对 transfer_id、ticket 32 字节与 route_epoch，消费一次性票据后打开写入；非 OPEN 首帧返回 `InvalidState`。
  - 票据：accept/resume 签发 32 字节随机票据、60 秒过期、一次性消费；重复使用已消费票据被拒；过期票据被拒；一次错误不清除有效票据（<3 次），三次失败作废。
  - 大块验证：70,000 字节单块（超过控制帧 65,536 上限）经 D 通道成功发送、写入、DATA_END 进入 READY，并最终提交发布到输出文件。
  - 端到端数据面：D 通道收齐块 + DATA_END 后 FileManager READY；提交准备/原子改名/commit_finish 后输出目录文件内容一致；已消费票据在新 D 连接重放被拒。

## 命令与结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 47 通过（含 m0_3_files_wire 2） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `git diff --check` | 不适用 | 非 Git 目录 |

## 未测项与已知限制

- 控制面尚未接入 business `asend/1` 会话：OFFER/MANIFEST 分页、ACCEPT 携带票据、RESUME/RESUME_STATE 区间列表、COMMIT/SAVED 回显、STATUS/STATE 查询、CANCEL 竞争、控制断开/超时与 PAUSED/READY 自动迁移未做端到端编排。
- 票据 3 次失败后的作废只做了表字段更新；未在数据通道层做“三次失败关闭新 D”的会话级验证；RESUME 同 resume_id 重放不改代次、并发 BUSY、30 秒恢复限时、60 秒进展超时未实现。
- D 通道未做主动提前排空/背压槽位（4 槽预算）、同任务多 D 并发拒绝、跨任务公平轮转。
- 双机同局域网、真实断电/介质耐久、Windows x64、NFC/K06 与独立实现互通保持 NOT_RUN。
- 回退：还原 protocol 文件帧增补、identity DATA_ALPN、files 票据列/方法、移除 `data.rs` 与 `m0_3_files_wire.rs`，恢复 `WORK.md`/OpenSpec 勾选。
