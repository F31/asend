# M0.4cq CLI send delivery=1 本地写完成

- 日期：2026-12-22
- 范围：`m1-send-delivery-one`
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 工具链：rustc/cargo 1.96.0；无新增依赖；CLI 子进程 + SQLite + 环回 TLS 测试
- 边界：**仅等级1尽力发送与本地 LOCAL_WRITE 完成；未实现等级1失败/重发/超时语义、多收件人/群组/配对流程；双机与平台验收 NOT_RUN。**

## 变更文件

- `crates/asend-core/src/storage.rs`：新增 `complete_local_write(sender,target,target_endpoint,message_id)`：仅允许 level=1 的已有投递记录；Queued/Sending/AckWait/Unknown → LOCAL_WRITE；LocalWrite 幂等；已更强状态不降级；LocalWrite 清空 receipt_result；不存在返回 DeliveryNotFound，等级不符 BadFrame。
- `crates/asend-cli/src/main.rs`：`send --delivery` 允许 1|2|3（其他值退出2）；等级1发送 Envelope 后不等待 Receipt，调用 `complete_local_write`，输出 `sent message=<hex> result=none endpoint=<hex> state=local_write`；等级2/3保持原回执流程。
- `crates/asend-cli/tests/node.rs`：端到端测试扩展：等级1发送断言输出 state=local_write、节点入库 count=4 且 receipt=false、客户端 outbound LocalWrite/receipt_result=None；重启去重断言 count=4；非法 delivery 改为0退出2（先红灯）。

## 验证结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 160 通过（端到端扩展） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 114 passed, 0 failed |

## 未测项与已知限制

- 等级1发送失败/超时/重发语义未做；发送帧成功后即标记 LocalWrite，不读取服务器可能发送的拒绝回执（尽力语义）。
- complete_local_write 的更强状态不降级、非等级1报错、未知投递报错分支未单独测试。
- 节点对等级1入库（messages 表）但 receipt=false；未验证重启后该消息去重计数的等级1单独场景（仅总计数随其他消息更新）。
- 无多收件人/群组/文件/配对流程；真实双机/网络故障/断电/Windows/NFC/K06/独立实现/M0 复核 NOT_RUN。
- 回退：还原 `storage.rs`、`asend-cli/src/main.rs`、`asend-cli/tests/node.rs`，删除本变更/证据并还原 `m1-node-runtime/tasks.md` 与 `WORK.md`。
