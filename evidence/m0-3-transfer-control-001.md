# M0.3c 文件传输控制面编排（OFFER/MANIFEST/ACCEPT/COMMIT/SAVED）

- 日期：2026-12-22
- 范围：M0.3c（业务 `asend/1` 控制面 + `asend-data/1` 数据面端到端：Offer/Manifest/Accept → D 通道 OPEN/BLOCK/DATA_END → DataReady → Commit → SAVED）
- 工作目录：`/mnt/e/projects/asend`（非 Git 仓库）
- 工具链：rustc/cargo 1.96.0；无新增依赖
- 边界：**RESUME/RESUME_STATE/STATUS/CANCEL/REJECT/STATE 的控制面条目尚未接入编排；双机、真实断电、Windows、NFC/K06 仍 NOT_RUN。**

## 变更文件

- 新增 `crates/asend-core/src/transfer.rs`（`send_file_transfer`：Offer→Manifest 分页→Accept→D 通道分块→data_end→DataReady→Commit→Saved；`receive_file_transfer`：校验 Offer/Manifest/嵌套 Entry/摘要→FileManager accept 发票据→D 通道接收→data_end→DataReady→Commit 校验→原子发布→Saved）
- 修改 `crates/asend-core/src/data.rs`（`send_open_id`/`send_data_end_id` 便捷入口）
- 修改 `crates/asend-core/src/lib.rs`
- 新增 `crates/asend-core/tests/m0_3_transfer_control.rs`
- 更新 `WORK.md` 与 OpenSpec M0.3c 变更

## 过程说明

本卡先实现 `transfer` 编排后写测试，首次运行 1 个端到端测试即通过，未保留“实现前失败测试”记录（流程偏差）；既有负向/严格测试未放宽。

## 覆盖内容

- 能力与身份：业务连接启用 `durable_receipt`/`envelope`/`file_v1`/`route_epoch` 并将 `file_v1` 列为 required；HELLO/AGREE 成功后待激活绑定激活，在同一 `asend/1` 连接上承载文件 C 控制帧。
- 发送方 `send_file_transfer`：
  - 发送 Offer（transfer_id、manifest_id、count、total_bytes、block_bytes），按 50 条/页发送 Manifest（page 连续、仅末页 last=1）。
  - 收到 Accept 校验 transfer_id/manifest_id/route_epoch/ticket；连接 `asend-data/1` D 通道，发送首帧 OPEN（ticket 一次性），按块长 4096 从源目录读取文件、计算每块 BLAKE3 并发送 BLOCK（10,000 字节 → 3 块），最后发送 DATA_END。
  - 等待 DataReady 校验 transfer_id/route_epoch，按源文件顺序计算 final_digest，发送 Commit 并校验 Saved 回显四字段。
- 接收方 `receive_file_transfer`：
  - 收取 Offer 与 Manifest 分页，校验页序/空页/条目总数，转成 `FileManifest::build` 严格校验（含路径/父目录/排序/连续 file_id）并比对 Offer 的 `manifest_id` 与 `total_bytes`。
  - `FileManager.create_offer`/`accept` 生成 32 字节票据与 epoch=1，发送 Accept；在独立数据监听上接受 `asend-data/1` 连接，`receive_open` 校验 OPEN/消费票据并进入 WRITING；逐块应用 BLOCK，DATA_END 完成屏障进入 READY，发送 DataReady。
  - 收到 Commit 校验四字段与 final_digest 后 `commit_prepare`→`publish_rename`→`commit_finish`，输出目录文件内容完整一致，发送 Saved（Commit echo）。
- 端到端验证：发送方与接收方 echo 相等（transfer_id/manifest_id/final_digest/route_epoch）；接收库状态 SAVED；输出文件 10,000 字节内容与源文件逐字节一致；双方绑定在 AGREE 后激活；控制面与数据面使用不同 ALPN 连接。

## 命令与结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 48 通过（含 m0_3_transfer_control 1） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `git diff --check` | 不适用 | 非 Git 目录 |

## 未测项与已知限制

- 控制面未接入 RESUME/RESUME_STATE（中断/断电续传经控制面）、STATUS/STATE 查询、CANCEL 竞争、REJECT/错误回执（当前校验失败只返回本地错误，不发送对应 C 错误帧）、READY/CHECK 自动超时器与断开暂停迁移。
- Manifest 分页固定 50 条/页，未按编码字节预算分页；大清单（120,000 条/64 MiB 累计上限）未压测。
- 未接入 `DataReady` 前 D 通道断开恢复（DataOutcome 错误传播直接失败）；未做票据 3 次失败关闭新 D 的会话级动作、D 背压槽位与多任务轮转。
- 未测源快照提交前变化（SOURCE_CHANGED）、双方提交/取消竞态、多端群发文件、QUIC、双机、真实断电/介质耐久、Windows x64、NFC/K06 与独立实现互通。
- 回退：删除 `transfer.rs` 与 `m0_3_transfer_control.rs`、回退 data.rs 两个便捷方法、还原 `lib.rs`、`WORK.md`/OpenSpec 勾选。
