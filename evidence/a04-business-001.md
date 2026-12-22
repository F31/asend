# A04 正式业务会话

- 日期：2026-12-22
- 范围：A04（`asend/1` 指定地址重连、HELLO/AGREE 能力协商、C/M 共享 T 连接、错误入口与同名异端点拒绝、未启用提供方不监听）
- 工作目录：`/mnt/e/projects/asend`（非 Git 仓库）
- 工具链：rustc/cargo 1.96.0；沿用 ADR-002 依赖，无新增依赖

## 变更文件

- 新增 `crates/asend-core/src/business.rs`（能力注册与协商、HELLO/AGREE 状态、TLS 业务连接、T 提供方策略与监听入口）
- 修改 `crates/asend-core/src/protocol/mod.rs`（Hello/Agree/Envelope 严格 schema、Pong、`Message` 编解码、逻辑通道表 `channel_for_frame`）
- 修改 `crates/asend-core/src/pairing.rs`（`BindingStore::validate_business_identity` 绑定主体/端点匹配）
- 修改 `crates/asend-core/src/lib.rs`、`crates/asend-core/tests/wire_codec.rs`、`Cargo.lock`
- 新增 `crates/asend-core/tests/business_session.rs`
- 更新 `WORK.md`、`openspec/changes/m0-1-proof-loop/tasks.md`

## 失败到通过记录

1. 先写 `crates/asend-core/tests/business_session.rs`，运行 `cargo test -p asend-core --test business_session`，退出 101：`asend_core::business` 不存在（正式会话路径尚未实现）。
2. 实现后首轮 7 测试中 1 失败：能力测试把 peer required 放在了不含该能力的 offered 上，先命中 `RequiredNotOffered`；修正用例为 peer offered 含 `file_v1` 但缺依赖 `route_epoch`，按规则被裁剪后命中 `MissingRequiredCapability("file_v1")`。
3. 增加 PING 自动回 PONG 后，`Pong` 解码分支未分开导致回环测试收到 `Ping`；修正 Frame 6 → `Message::Pong` 后通过。
4. 最终 `cargo test --workspace --locked` 退出 0：28 个测试通过（contract_vectors 1、wire_codec 10、pairing 10、business_session 7）。

## 覆盖内容

- 能力与版本：`major=minor=1`；注册表 13 项（含 3 项封存拒绝宣告）；名字 1～48 字节 `[a-z0-9_]`、最多 32 项、严格升序/重复拒绝；required 必须属于本端 offered；依赖反复裁剪（`file_v1` 依赖 `route_epoch`/`durable_receipt`）；必须覆盖 envelope 与 durable_receipt 两项基础能力及双方 required；失败关闭不降级；`max_control` 4096～65536 且 AGREE 后取双方较小。
- HELLO 校验：主体 domain/peer 16 字节非零、endpoint_id 等于实际 TLS 证书 SPKI pin、instance/nonce 16 字节；绑定必须匹配实际证书与主体；待激活绑定允许 HELLO 身份检查，只有 AGREE 成功才 `activate_after_agree(..., true)` 激活。
- 握手顺序：发起端先发 HELLO，对端回 HELLO；发起端发 AGREE，对端独立计算并原值回送；双方逐字段核对版本、selected、max_control 与双方 nonce；每步 10 秒超时。
- 同 T 连接：回环 TLS 上完成握手后，同一连接发送 C 通道 PING 并自动回 PONG（同 nonce），再发送 M 通道 Envelope 并成功解码；逻辑通道表验证 5→C、10→M、24→D、50→Pair、3→Deny、未知→Unknown。
- 负向：
  - 缺必需能力（`file_v1`）失败，双方绑定保持 Pending 不激活。
  - 同名异端点：绑定名册中该主体已绑定客户端 A 的 pin，客户端 B 同 domain/peer 连接被拒，原 Pending 不被覆盖/激活。
  - 错误入口：配对 ALPN `asend-pair/1` 连接业务入口握手失败；业务 ALPN 上先发 PING 而非 HELLO 被拒。
  - 握手中止：对端读到 HELLO 后断开，发起端失败，待激活绑定保持 Pending。
  - 提供方：`ProviderPolicy::disabled_all()` 时监听绑定返回 `ProviderDisabled`，连接直接返回同一错误，无静默改投。
- 回退：移除 `business.rs` 与业务测试、回退协议新增消息/通道表与 `Cargo.lock`，还原 `lib.rs`、`WORK.md`/tasks 勾选。

## 命令与结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 28 通过（business_session 7、pairing 10、wire_codec 10、contract_vectors 1） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `git diff --check` | 不适用 | 非 Git 目录 |

## 未测项与已知限制

- 发现（UDP Probe）、绑定复用、固定群、文件、存储与持久收件尚未实现（A05/A06 及后续）。
- 能力列表中的 M1a 能力仅按注册表参与交集；未实现其帧与语义；封存 3 项只做拒绝。
- 10 秒握手超时常量已实现但未用真实 10 秒等待测试；握手中止以对端立即断开覆盖。
- `PairingWindow` 仍未接入 `accept_business`（沿用 A03 记录，接口供上层入口约束）。
- 未测 Windows、真实双机、断电耐久、TLS 1.2/降级尝试（配置仅 TLS 1.3）。

## 下一步

- A05 单目标持久收件：固定目标、持久化发送快照、SQLite 单写事务内去重+收件、提交后回执、幂等与同键异文冲突。
