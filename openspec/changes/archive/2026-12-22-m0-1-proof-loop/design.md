## Context

仓库当前只有 `reference/v0.10.1`（只读评审包）、`docs/asend_V0.10.1` 评审材料、启动指南与 `evidence/linux-static.json`（静态 PASS），没有 Cargo 工程、产品代码或实机执行。约束来自 `AGENTS.md`：单次一张任务卡（除非用户明确连续推进）；先写失败行为测试再最小实现；Rust 核心无界面/无外部服务；协议解析不做网络或数据库 I/O；限制队列与在途字节；新增依赖需 ADR；不改参考原件。技术输入：D01 A20.1/A21、D02 P01～P05、contracts 的 `asend.proto`、`frames.yaml`、`logical-channels.yaml`、`pairing.md`、`storage.yaml`、`message-state.yaml`、`protocol-tests.csv`、`test-vectors/wire.json`。

## Goals / Non-Goals

**Goals:**
- 交付 M0.1 可复验闭环：A00 → A01 → A02 → A03 → A04 → A05 → A06，每卡独立证据。
- 形成可重复的本地验证（回环/双进程）与明确未测项（双机/断电/独立实现）。
- 为后续 M0.2～M0.4 与 V0.10.1 节点能力留下清晰依赖顺序，不提前引入。

**Non-Goals:**
- 不进入 M0.2 发现与固定群、M0.3 文件传输、M0.4 混合流量/过载。
- 不实现 GUI、Tauri/WebView、移动端、Console、智能体、QUIC/Iroh、MCP/A2A/ANP。
- 不启用 X96～X101 任何隔离候选或未协商能力；不声称协议冻结。
- 不修改 `reference/`、不改写校验器/摘要/台账、不伪造成功回执。

## Decisions

1. **Workspace 布局**：`crates/asend-core`（protocol/identity/network/delivery/storage/sdk 模块逐步增加）、`crates/asend-cli`（仅调用 SDK 演示双方流程，禁止直写数据库或自行签发回执）、`crates/asend-bench`（双进程、故障注入、测量；测试开关与凭据不进入正式构建）。`asend-desktop` 仅保留边界，M0.1 不建 GUI 依赖。替代方案：单 crate 起步，但会妨碍 A01 的裁剪与后续分工。
2. **异步与阻塞隔离**：Tokio 负责网络与计时，SQLite/哈希/文件用有界阻塞队列；先申请字节预算再读取。替代方案：每操作 spawn_blocking 无界队列，可能耗尽内存。
3. **严格解码**：手写长度前缀与原始 wire 预检（不复用 `contracts/check.py`），通过后由 `prost` 解码并检查 optional presence、重复单值、保留段与 uint32；保留显式零值语义。替代方案：直接 `prost::Message::decode` 会丢失 presence、重复与保留号拒绝能力。
4. **传输**：T 为 TCP + TLS 1.3 mTLS（`rustls`），配对 ALPN `asend-pair/1`，业务 `asend/1`；一条 T 连接上 C/M 分帧共享，D 留待 M0.3。禁止用三条 TCP 替代。
5. **身份**：单张自签 X.509 v3 Ed25519 证书（RFC 8410），SPKI SHA-256 精确绑定；证书生成/解析用成熟库，私钥不出设备、不落日志。待激活绑定单独存储，仅 HELLO/AGREE 成功后激活。
6. **持久状态**：SQLite 单写短事务，WAL 可评估但不预设；接收去重+插入同一事务，网络/文件操作在事务外；发送快照先持久化；提交后才写/发回执并绑定主体与端点。替代方案：内存去重+事后落盘会在崩溃时产生双份收件。
7. **可测性**：受控时钟、随机 nonce 注入、假网络、临时目录、崩溃故障点均可重放；不把测试密钥/容错捷径编入正式构建。
8. **依赖准入**：候选库按指南逐项做 ADR（问题、候选、验证、许可证、默认特性、平台/体积、决定与可逆退出），先做证书互验、严格帧、崩溃恢复试验再写入 Cargo.toml。
9. **后续路线**（本次不实施）：A06 通过后先按 A20.1 做 M0.2 发现/绑定复用/固定群，再 M0.3 文件与恢复、M0.4 混载与撤权、M0 复核；V0.10.1 按附件 24 六步（节点运行时 → 托管与许可 → 频道与分发 → 内容组件 → 治理副本 → 容量演练）另立 OpenSpec 变更，每阶段以 `cases101.csv` 与附件 25 为验收门槛；桌面原型、移动端、Console、AI 能力在 M0 后独立立卡。

## Risks / Trade-offs

- [严格 wire 预检与 prost 语义偏差] → 向量与负例经真实入口逐条断言，并补分片/连续帧/零长/超限/保留号测试，冲突时以 D02 P01 与 `asend.proto` 为准并记录。
- [rcgen/Ed25519 库与 rustls 版本组合导致证书互验失败] → 先做独立证书互验 ADR 与试验，失败不进入业务代码。
- [SQLite WAL 与提交后断电语义差异] → 进程崩溃与真实断电分开报告，不把 kill 进程写成断电耐久。
- [回环通过被误读为双机/协议冻结] → 证据模板强制分列回环/双进程/双机/独立实现，缺失写 NOT_RUN。
- [参考包工具链严格锁 3.12] → 记录环境差异并标严格复验待办，不改原件。
- [A06 无双机] → 双机项保持 NOT_RUN，作为进入 M0.2 前的显式未决项，不阻塞可本地验证的 A00～A05。

## Migration Plan

无存量代码与数据。回退方式：每张卡独立提交（不自动提交，仅在用户要求时）；失败时 revert 该卡变更文件并保留 evidence 失败记录，`WORK.md` 状态改回未通过；参考原件无需回退。

## Open Questions

- M0 首个支持目标 Windows x64，本机 Linux/WSL：双机验收与真正断电耐久何时具备环境？
- 证书库与 SQLite 绑定选型待 ADR（例如 `rcgen` 与 `ed25519-dalek`，`rusqlite` bundled 的授权与体积）。
- 双机验收是否作为进入 M0.2 的硬门槛，或允许单机双进程证据先行（指南要求 A06 后双机验收，应保留 NOT_RUN）。
