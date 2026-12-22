# M0.2 附近发现、绑定复用与固定群逐端分发

- 日期：2026-12-22
- 范围：M0.2 本地研发与回环验证（UDP 发现、发现候选缓存、绑定 pin 选择、固定群能力校验与逐端分发、配额事务、离线端点单列）
- 工作目录：`/mnt/e/projects/asend`（非 Git 仓库）
- 工具链：rustc/cargo 1.96.0；沿用 ADR-002/003 依赖，无新增依赖
- 边界：**双机同局域网验收仍为 NOT_RUN（A06 记录不变）；本卡证据只覆盖本机回环与单元/集成测试，不代表双机或独立实现互通。**

## 变更文件

- 新增 `crates/asend-core/src/discovery.rs`（ASND v01 报文严格编解码、Probe 直接编码、UDP `probe_once`/`respond_once`、90 秒候选缓存）
- 新增 `crates/asend-core/src/group.rs`（`FixedGroup`/`GroupMember`、发/收组消息校验、`receive_group_envelope`、`dispatch_fixed_group`）
- 修改 `crates/asend-core/src/storage.rs`（`prepare_group_outbound` 原子配额预留、`QuotaExceeded`、逐端点投递快照）
- 修改 `crates/asend-core/src/lib.rs`
- 新增 `crates/asend-core/tests/m0_2_discovery_group.rs`
- 更新 `WORK.md` 与 OpenSpec M0.2 变更任务

## 失败到通过记录

1. 先写 `crates/asend-core/tests/m0_2_discovery_group.rs`，运行 `cargo test -p asend-core --test m0_2_discovery_group`，退出 101：`asend_core::discovery`/`group`、`prepare_group_outbound` 等不存在（M0.2 路径尚未实现）。
2. 实现后 5 个测试中 1 失败：固定群分发测试查询投递时误用全 0xaa 消息 ID，而模板末字节为 0x33，返回 `DeliveryNotFound`；改用模板实际 ID 后通过。
3. 修正 clippy：`alias.as_bytes().len()` 改 `alias.len()`、复杂元组提为类型别名、测试多余 `matches!(... Err(_))` 改 `is_err()`；最终 `clippy -D warnings` 通过。
4. 最终 `cargo test --workspace --locked` 退出 0：41 个测试通过（m0_2_discovery_group 5、a06_fault_recovery 4、delivery 4、business_session 7、pairing 10、wire_codec 10、contract_vectors 1）。

## 覆盖内容

- 发现报文（P03 / Probe 字段字典）：
  - 头部 `ASND` + 版本 01 + 类型 01 探测/02 应答；Probe 直接编码不套 Frame；整包 ≤1200 字节；probe_id/instance_hint 各 16 字节非零；alias 可选 ≤64 字节；响应 port 必填 1～65535，探测不允许携带 port；重复字段/未知字段/错误 wit 类型/坏头/版本/类型拒绝。
  - UDP 回环：`respond_once` 接受探测并回显 probe_id，`probe_once` 仅接受 5 秒窗口内匹配 probe_id 的单播应答，候选地址取收包源 IP + 应答声明 TCP 端口；probe_id 不匹配时忽略并 `Timeout`。
  - 候选缓存：90 秒 TTL（89 秒保留、90 秒过期清理）；相同 alias 不同 instance/地址不合并。
- 同名不误投与绑定复用：
  - 两个发现应答使用相同 alias，分别指向真实服务端与诱饵服务端；客户端以已绑定 SPKI pin 连接，诱饵端点证书 pin 不符连接失败且无投递；真实候选连接成功，待激活绑定在 AGREE 后激活，持久消息收到回执并推进 DELIVERED；诱饵收件库 0 行。
  - 发现候选不携带信任身份，仅提供地址；最终信任仍由 A03/A04 精确 pin 与绑定主体决定。
- 固定群（P05/P12）：
  - `FixedGroup` 带外预置 conversation_id、版本 epoch=1、成员主体与端点 pin；拒绝零会话、空/重复成员主体、重复端点；发送方与接收 local 均须为成员。
  - 组消息必须 conversation_id 匹配、`group_epoch=Some(1)`、required 含 `group_v1` 且升序无重复；陌生发送者 `NotMember`，错误 target `InvalidGroup`，未知会话/错误版本/缺能力分别拒绝；接收校验通过后复用 A05 事务去重/收件/回执。
  - 逐端分发：同一消息 ID 按成员目标分别生成固定端点投递快照；逐端独立连接与回执；两个在线成员各 1 条收件行并各得 Receipt→Delivered，离线/拒绝连接成员列入 `offline` 且投递保持 Queued，其他成员不受影响；失败成员列入 `failed`。
  - 满额无部分预留：3 个目标、配额 2 时 `prepare_group_outbound` 返回 `QuotaExceeded`，`deliveries=0`、`messages=0`；配额 3 时同一事务原子插入 3 条；重复同组消息幂等不增行；同键不同正文 `IdConflict`。

## 命令与结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 41 通过（含 m0_2_discovery_group 5） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `git diff --check` | 不适用 | 非 Git 目录 |

## 未测项与已知限制

- 双机同局域网发现/配对/收件仍 NOT_RUN（无第二台机器）；真实路由器广播/多网卡/广播阻断、源地址接口校验、端口统一配置未测。
- 发现仅实现一次性探测/应答与缓存；未实现持续监听、发现预算/限流（K03）、mDNS/DNS-SD 试验、手动地址来源优先级。
- 固定群仅本地带外预置内存对象；未做群成员存储表持久化、群撤权/退群、群消息展示排序（created_ms, sender, message_id）与本地到达序号持久化。
- 逐端分发为顺序连接，未做并发调度、重试退避与跨任务公平队列；没有连接地址的成员与连接被拒成员都归入 offline（当前分类：`Io`/超时为 offline，其他 TLS/绑定错误为 failed）。
- 未实现 M0.3 文件目录/块/屏障/恢复、M0.4 混合负载与过载；未测 Windows。
- 回退：删除 `discovery.rs`、`group.rs` 与 `m0_2_discovery_group.rs`，回退 storage 配额方法/错误与 `lib.rs`、还原 `WORK.md` 与 OpenSpec 勾选。
