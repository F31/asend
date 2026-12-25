# ADR-003 A05 持久收件存储依赖准入

- 日期：2026-12-22
- 状态：已采纳（覆盖 A05 单目标持久收件，A06 沿用；ARC-05/ARC-10 修订存储实现，见下方“后续修订”）
- 范围：M0.1 / A05 消息与投递快照、去重事务、回执证据

## 问题

A05 需要按 P04～P05、`contracts/storage.yaml` 与 `message-state.yaml` 固定投递目标，把发送快照、接收去重与收件写入同一持久事务，并保证提交前无送达回执、提交后回执匹配主体与端点。项目指南候选为 `rusqlite`，需 ADR 准入。

## 候选与准入

| 依赖 | 用途 | 替代 | 许可证 | 默认特性/启用特性 | 平台与体积影响 |
|---|---|---|---|---|---|
| `rusqlite` 0.44 | SQLite 单连接、短事务、WAL、参数化 SQL | sqlx（异步池，过重）、手写 FFI | MIT | 启用 `bundled`（内嵌 SQLite C 源，避免系统库版本差异） | 编译增加 C 编译时间与静态链接体积；不引入异步运行时或外部服务；跨平台无系统 SQLite 依赖 |

试验（`/tmp/opencode/sqlite-trial`）：`rusqlite 0.44` + `bundled` 在 Linux 本机构建通过，SQLite 3.55.0；建表、参数化插入、BLOB 读写与 `PRAGMA` 查询成功（输出 `ok rows=1 sqlite=3.55.0`）。

## 决定

1. 采用 `rusqlite`（`bundled`）单连接 + `Mutex` 串行写；SQLite 写事务用 `BEGIN IMMEDIATE`，网络与文件操作在事务之外；接收去重、收件写入与投递记录在同一事务，提交成功后才生成回执。
2. 开启 WAL 与 `synchronous=FULL`（进程崩溃与写入持久优先；真实断电耐久仍需 A06 设备试验，不用本设置冒充）。
3. 表按 `storage.yaml` 逻辑键落地：`messages`（本地主体、原始主体、message_id）、`deliveries`（本地、原始、message、target、endpoint）、`receipt_evidence`（delivery 键 + evidence_id）；内容正文只在本地库内，日志与证据快照不输出正文/密钥。
4. 消息不可变字段（target、message_id、content、content_type、created/ttl/delivery）重投必须一致；同键异文返回 `IdConflict`；原目标端点不可更换。
5. 不采用示例 SQL 直接当生产迁移；建表语句在本 ADR 后随模块固定并带 schema version。

## 后续修订（ARC-01/05/10/13）

- SQLite schema 以 `PRAGMA user_version=1` 事务化初始化并显式拒绝旧/未知版本（旧迁移/补列分支已删除）；只读打开不建表/不迁移。
- 单 `Mutex<Connection>` 已替换为 `asend-store-sqlite` crate：有界 `SqliteWriter` 单写队列（短 `BEGIN IMMEDIATE` 事务）+ 只读 `SqliteReader`；应用/领域层通过端口访问，不依赖 rusqlite；查询/分页在只读连接上完成。ADR 中“单连接 + Mutex 串行写”的历史描述由本修订取代，WAL/`synchronous=FULL` 与事务外网络/文件操作原则保留。
- 当前入口、版本记录与回退说明见 `docs/architecture.md` 与 `docs/adr/ADR-005-architecture-governance.md`。

## 可逆退出

移除 `storage` 模块与 `delivery` 测试、从 `Cargo.toml` 去掉 `rusqlite` 并更新 `Cargo.lock`、还原 `WORK.md`/tasks 勾选即可回到 A04 状态；不触碰 `reference/` 与既有证据。
