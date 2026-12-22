## Why

asend 仓库目前只有只读评审包 `reference/v0.10.1`、启动指南、`WORK.md` 与静态证据 `evidence/linux-static.json`，尚无产品代码、Cargo 工程或任何实机执行记录。V0.10.1 设计包明确要求先完成 A00 盘点，再按 A01～A06 交付 M0.1 首条持久消息闭环；协议 1.1-r2 未冻结，不能跳过基础链路直接进入节点托管、群组或 GUI。现在需要把 A00～A06 的任务、验收标准与后续排期固化为 OpenSpec 变更，避免每张卡各自发挥或把静态 PASS 误报为产品通过。

## What Changes

- 建立最小 Cargo workspace（`asend-core`、`asend-cli`、`asend-bench`），核心不依赖 GUI、WebView、外部服务；`asend-desktop` 仅保留边界。
- 新增严格 wire 编解码：4 字节大端长度前缀 + Protobuf，先长度与原始 wire 校验再解码，覆盖 `contracts/test-vectors/wire.json` 12 条向量与分片、连续帧、零长、超限前不分配等回归。
- 新增首次配对：TLS 1.3 双向 Ed25519 证书、`asend-pair/1` 专用入口、Frame 50/51 双向确认、待激活绑定、断线重连、拒绝指纹不符/超时/取消/错序/业务帧。
- 新增正式业务会话：按 P03 指定地址重连、`asend/1` 协商 C/M 共享连接、缺能力与错误入口拒绝、未启用提供方不监听。
- 新增单目标持久收件：固定目标、持久化发送快照、接收去重与收件同一 SQLite 事务、提交后回执、同 ID 同内容幂等与同键异文冲突。
- 新增故障与验收：提交前终止、提交后丢回执、双进程恢复正常、迟到/过期/撤权/错误端点负例；双机验收在无第二台机器时显式记 NOT_RUN。
- 记录每张卡的证据到 `evidence/`，更新 `WORK.md`，不改写 `reference/` 下契约、样例、校验器、摘要或基线台账。

## Capabilities

### New Capabilities

- `engineering-baseline`: A00 工程盘点与本机复验、A01 干净构建/测试入口与契约向量加载。
- `strict-wire-codec`: A02 严格帧长度与原始 wire 校验、Protobuf 解码与负向回归。
- `device-pairing`: A03 首次配对、证书身份核对、双向确认、待激活绑定与重连。
- `business-session`: A04 正式业务会话、指定地址重连、能力协商与 C/M 共享 T 连接。
- `durable-delivery`: A05 单目标持久收件、去重事务、提交后回执与幂等/冲突处理。
- `fault-recovery-acceptance`: A06 崩溃/丢回执恢复、负例与双进程/双机验收分账。

### Modified Capabilities

（无，`openspec/specs/` 尚无既有能力。）

## Impact

- 新增：`Cargo.toml`、`crates/asend-core/**`、`crates/asend-cli/**`、`crates/asend-bench/**`、`openspec/**`、`evidence/**`、`.venv/`（验证用，不入库）。
- 修改：`WORK.md` 增加各卡执行记录；`.opencode/` 新增 OpenSpec 命令与技能（`openspec init` 已生成）。
- 不修改：`reference/**`、`docs/**`、`AGENTS.md` 的工程约定、已有 `evidence/linux-static.json`。
- 依赖候选（需 ADR 准入）：`tokio`、`rustls`/`tokio-rustls`、`prost`、`rusqlite`、`rcgen`/Ed25519 证书库；每项新增前记录用途、替代、许可证、默认特性、平台与体积影响。
- 外部系统：仅本机回环与双进程验证；双机同局域网验收依赖第二台机器，缺失时记录 NOT_RUN。
- 后续路线（本次不实施）：M0.2 发现与固定群、M0.3 文件清单/提交/恢复、M0.4 混合流量与过载、M0 复核；再按 V0.10.1 附件 24 六步推进节点运行时、托管与许可、频道与分发、内容组件、治理副本、容量演练；AI/群组/客户端 UI 分别在 M0 通过后独立立卡。
