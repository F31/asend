# A05 单目标持久收件

- 日期：2026-12-22
- 范围：A05（固定投递目标与发送快照、SQLite 事务内去重/收件、提交后回执、幂等与同键异文冲突、回执主体/端点校验）
- 工作目录：`/mnt/e/projects/asend`（非 Git 仓库）
- 工具链：rustc/cargo 1.96.0；新增 `rusqlite 0.44 (bundled)`，试验与准入见 `docs/adr/ADR-003-a05-sqlite-storage.md`

## 变更文件

- 新增 `crates/asend-core/src/storage.rs`（`MessageStore`、`Subject`、`DeliveryState`、`DeliverySnapshot`、发送/接收/回执/查询与脱敏快照）
- 修改 `crates/asend-core/src/protocol/mod.rs`（Frame 11 Receipt 严格 schema 与编解码）
- 修改 `crates/asend-core/Cargo.toml`、`Cargo.lock`、`crates/asend-core/src/lib.rs`
- 新增 `crates/asend-core/tests/delivery.rs`、`docs/adr/ADR-003-a05-sqlite-storage.md`
- 更新 `WORK.md`、`openspec/changes/m0-1-proof-loop/tasks.md`

## 失败到通过记录

1. 先写 `crates/asend-core/tests/delivery.rs`，运行 `cargo test -p asend-core --test delivery`，退出 101：`asend_core::storage` 不存在、`Message::Receipt` 不存在（持久收件路径尚未实现）。
2. 实现 storage 与 Receipt 后修正测试中 `Receipt.endpoint_id` 为 `Vec<u8>` 的类型与未用变量；4 个测试全部通过。
3. Clippy 报告 `Option<(Vec<u8>, String, Vec<u8>, Vec<u8>, Vec<u8>, Option<i64>)>` 类型过复杂与测试 `&PathBuf` 参数；引入类型别名并改 `&Path` 后 `-D warnings` 通过。
4. 最终 `cargo test --workspace --locked` 退出 0：32 个测试通过（delivery 4、business_session 7、pairing 10、wire_codec 10、contract_vectors 1）。

## 覆盖内容

- 存储与事务：
  - SQLite 单连接 + Mutex 串行写；`WAL`、`synchronous=FULL`、`busy_timeout=0`；`BEGIN IMMEDIATE` 短事务；网络在事务外（回环用例先持久化发送快照再发送）。
  - 表按 `storage.yaml` 语义落为 `messages`（local、origin、message 去重）、`deliveries`（local、origin、message、target、endpoint，含状态与不可变 canonical 快照）、`receipt_evidence`（delivery 键 + evidence_id）。
  - 接收去重查询、消息写入、收件投递行写入在同一事务；只有 `commit()` 成功后才构造并返回 Receipt。用第二连接 `BEGIN EXCLUSIVE` 阻塞写入，验证提交失败时无回执、消息/投递计数均为 0；释放后重投成功。
- 发送快照与目标固定：
  - `prepare_outbound` 在任何网络发送前持久化固定目标与 `target_endpoint`，初始状态 QUEUED。
  - 同发送者同消息同内容重投幂等；同键异文 `IdConflict`；相同消息 key 更换 target/endpoint 被 `ImmutableTargetViolation` 拒绝；同端点重投不新增行。
- 接收幂等与冲突：
  - 同 ID 同内容重投返回原 Receipt（result=2、message_id、endpoint_id），`duplicate=true`，messages/deliveries 计数保持 1。
  - 同键异文返回 `IdConflict`，不覆盖原内容、不生成新回执。
  - 两个独立目录各自建库，发送库与接收库互不共享行；接收库收件 1、发送库 messages 0。
- 回执绑定：
  - Receipt 必须匹配发送者/目标主体、固定 `target_endpoint`、实际 TLS 对端 endpoint（两者均需等于快照端点）；错误端点返回 `ReceiptEndpointMismatch` 且投递保持 QUEUED；未知主体/投递返回 `ReceiptUnknownDelivery`。
  - 正确回执将唯一投递推进为 DELIVERED、记 receipt_result=2 与 receipt_evidence=1；重复回执幂等、证据不重复；更强终态不被迟到弱证据覆盖。
- 期限与字段（P05.1/P04）：
  - `ttl_seconds` 1～604800、受检乘法/加法溢出 `BadFrame`；created_ms 超前 >300000 ms 返回 `ClockUntrusted`，恰好 300000 ms 允许；到期边界：created=1000/TTL=1s 在 now=1999 接受、now=2000 返回 `Expired`；target 不匹配 `InvalidTarget`；正文 >32 KiB `BadFrame`；失败均不落行、不回执。
- 端到端回环：
  - 业务 TLS 连接完成 HELLO/AGREE 后发送 Envelope；接收端事务提交后发回 Receipt；发送端按实际对端 endpoint 校验后状态 QUEUED→DELIVERED。
  - 模拟首份回执丢失后重发同 ID/同内容，接收端返回同一回执且仅 1 条收件行，发送端仍 DELIVERED 且证据计数为 1。
- 脱敏快照：`sanitized_snapshot` 只含主体/端点/消息 ID/状态/回执结果，不含正文；测试断言渲染结果不含正文 "hello durable" 且含 Delivered，收件数量由 `counts()` 给出。

## 命令与结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 32 通过（delivery 4、business_session 7、pairing 10、wire_codec 10、contract_vectors 1） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `git diff --check` | 不适用 | 非 Git 目录 |

## 未测项与已知限制

- 仅实现 A05 所需状态：QUEUED、发送端回执推进 DELIVERED/ACCEPTED/REJECTED/EXPIRED 与接收端 DELIVERED/ACCEPTED/LOCAL_WRITE；未实现 P05.3 完整 SENDING/ACK_WAIT/UNKNOWN 重试状态机、P05.4 未决位与迟到确认裁决（A06 故障恢复继续）。
- 接收端按 `messages` 总行数返回 message_count（单本地主体测试）；多 local 主体分目录/分表计数需后续确认。
- 未做 SQLite schema 版本迁移器（当前 `CREATE TABLE IF NOT EXISTS`，无 user_version 升级）；未做真实断电/fsync 耐久试验、Windows、双机验收。
- 未实现固定群逐端分发（M0.2）、TLS 重连后自动恢复未决投递；回执丢失通过显式重投验证。
- 回退：移除 `storage.rs`、`tests/delivery.rs`、Receipt 协议扩展与 `rusqlite` 依赖，恢复 `Cargo.lock`、`lib.rs`、`WORK.md`/tasks 勾选。

## 下一步

- A06 掉电边界与双机验收：提交前终止、提交后丢首份回执重启恢复、原 ID/端点重投唯一收件行、过期/撤权/迟到回执/错误端点负例；双进程与双机证据分账。
