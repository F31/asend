# M0.4cp CLI send 发送等级2/3选择

- 日期：2026-12-22
- 范围：`m1-send-delivery-level`
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 工具链：rustc/cargo 1.96.0；无新增依赖；CLI 子进程 + SQLite + 环回 TLS 测试
- 边界：**仅支持 delivery=2/3；未实现等级1无回执发送、result=4/5、多收件人/群组/配对流程；双机与平台验收 NOT_RUN。**

## 变更文件

- `crates/asend-cli/src/main.rs`：`send` 新增 `--delivery 2|3`（默认3，其他值退出2）；Envelope.delivery 使用该值；回执应用后按等级校验状态（等级2→Accepted，输出 `state=accepted`；等级3→Delivered，输出 `state=delivered`）；非预期状态（含 Rejected）继续报错退出1。
- `crates/asend-cli/tests/node.rs`：端到端测试扩展：节点运行中发送等级2消息，断言 CLI 输出 result=1/state=accepted、节点入库 count=3、客户端 outbound 状态 Accepted/receipt_result=1；更新重启旧消息去重断言 count=3；非法 `--delivery 1` 退出2测试（先红灯）。

## 验证结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 160 通过（端到端扩展） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 113 passed, 0 failed |

## 未测项与已知限制

- 等级1（LocalWrite/无回执）发送未实现也未测试；等级2/3 各验证一次，多等级切换/重启后 outbound Accepted 状态读取未测。
- 未实现过期(4)/代存(5)回执发送端处理；等级2服务端内存/持久语义仅用现有 MessageStore 行为，未做重启消息丢失验证。
- 无多收件人/群组/文件/配对流程。
- 真实双机/网络故障/断电/Windows/NFC/K06/独立实现/M0 复核 NOT_RUN。
- 回退：还原 `asend-cli/src/main.rs`、`asend-cli/tests/node.rs`，删除本变更/证据并还原 `m1-node-runtime/tasks.md` 与 `WORK.md`。
