## 执行顺序与约束

- 顺序：ARC-01 → ARC-02 → ARC-03/ARC-04/ARC-05 → ARC-06 → ARC-07 → ARC-08 → ARC-09 → ARC-10 → ARC-11 → ARC-12 → ARC-13。
- 所有任务在实现前保持未勾选；仅当行为测试、负向/恢复验证、fmt/check/test/clippy、证据与 WORK.md 记录齐全后勾选。
- 无向前兼容：旧格式显式拒绝，不保留兼容迁移/包装器；旧数据由操作者显式备份或重置，禁止静默覆盖。
- 每个任务单独验收，未执行的真实平台/双机/断电/基准项记 NOT_RUN。

## 1. 基线清理与一致性

### ARC-01 清理兼容层与版本化 schema

- [x] 1.1 先写失败测试：新库事务化初始化、schema 版本写入、旧版本/未知版本显式拒绝、只读打开无副作用、初始化中断回滚、并发初始化、Windows 测试句柄释放顺序（8 项初始红灯，补并发/回滚/负向后 9 项通过；见 evidence/arc01-baseline-001.md）。
- [x] 1.2 删除 `storage/sqlite.rs::ensure_conversation_columns` 及旧 schema 迁移分支；删除 `files.rs` 旧列探测与补列逻辑；实现事务化 schema 初始化和明确版本检查（含 `BEGIN IMMEDIATE` 重检与旧库拒绝不改写）。
- [x] 1.3 分离启动初始化、普通打开与只读打开；更新 desktop/CLI/mobile/node/bench 调用方，只读查询不建表、不迁移、不依赖目录写权限（桌面只读投影、CLI group-show/console、mobile 改只读入口）。
- [x] 1.4 集中超时、并发、队列/帧/字节上限、默认文件/数据名称等配置到强类型配置/常量；启动时校验非法配置，清理重复魔数（新增 `config.rs`，runtime 非法零值校验沿用并通过测试）。
- [x] 1.5 清理死代码、未使用导出、旧格式测试与重复验证助手；确认无调用后删除，修复 Windows 测试清理顺序（删除旧 migration 测试与迁移分支，files_summary 先释放句柄；死代码清理经 clippy -D warnings 验证）。
- [x] 1.6 运行 fmt/check/test/clippy 与 openspec strict，记录证据、NOT_RUN 项和可逆回退（全量 209 测试通过、openspec 127 passed；证据 evidence/arc01-baseline-001.md）。

### ARC-02 数据目录单写所有权与统一持久化组件

- [x] 2.1 先写失败测试：双写者竞争、只读目录、写入中断、修订冲突、损坏文件拒绝覆盖、临时文件并发、保存错误传播（初跑因新模块缺失编译失败退出 101；实现后 6 项行为测试与中断注入单测通过；见 evidence/arc02-data-dir-persistence-001.md）。
- [x] 2.2 实现 `DataDir` 单写所有权锁与显式只读模式，接入 desktop/CLI/node/mobile 启动路径；锁不跨 await 持有，拒绝时给出明确错误/退出码（`.asend-data.lock` + 标准库 `try_lock`；CLI/desktop 跨进程拒绝测试通过；所有权为进程生命周期的文件句柄，未增加跨 await 的 MutexGuard）。
- [x] 2.3 实现统一原子持久化组件：唯一临时文件、`sync_all`、原子替换、版本/修订检查、权限、损坏处理和错误报告（`persist.rs` 的 `PersistentJson`/`atomic_write`；`format_version`/`storage_revision`、只读/损坏/未知版本/修订冲突拒绝与中断清理验证通过）。
- [x] 2.4 将桌面绑定/操作/偏好/公告/收件箱/成员/接力/文件等状态文件迁移到统一组件；删除各处重复的读写、临时文件和 rename 代码（含 contacts/BindingStore/identity；桌面旧 `.tmp` 读写路径已删除）。
- [x] 2.5 定义每个存储域的唯一写者和格式版本；补齐并发/中断/恢复验证并记录证据（`data_dir.rs` 记录存储域所有权与版本来源；桌面各 `*_FORMAT_VERSION`、`BINDINGS_FORMAT_VERSION` 与 SQLite schema 版本）。

### ARC-03 绑定仓储与可靠退出

- [x] 3.1 先写失败测试：双写者/只读目录/写入中断/撤销后重启/损坏绑定停止授权/CLI 与桌面先后操作/运行时退出不覆盖新撤销（三组测试初跑因 `binding_repository` 契约缺失退出 101；实现后覆盖修订/损坏/只读/写失败清理/撤销重启/旧快照冲突/并发撤销/CLI ready 前撤销/桌面运行中撤销冲突；见 evidence/arc03-bindings-exit-001.md）。
- [x] 3.2 定义 `BindingRepository` 并实现原子替换、版本检查和损坏拒绝；`BindingStore` 仅保留内存模型，不再直接读写文件（`binding_repository.rs` 持有 Arc<Mutex> 与 `PersistentJson::save_checked`；删除 `BindingStore::save/load` 与 `PairingError::Storage`，architecture 守卫校验）。
- [x] 3.3 桌面运行时、CLI、无头节点统一经仓储加载/保存/撤销；撤销持久化成功后才返回成功，损坏时 fail closed（桌面共享 `ServerState.bindings`；CLI pair/node/send/send-group/file 与 bench 均经仓储；运行中 `runtime_revoke` 持久化成功后才 200；损坏绑定拒绝授权且不改写）。
- [x] 3.4 统一退出顺序：停止接单 → 排空 → 提交绑定 → 关闭运行时 → 报告失败；删除忽略 `save`/`shutdown` 结果的路径（桌面 host 与 CLI node 均按序提交/关闭并汇总错误；`runtime_stop` 失败返回 500 并记录 `last_error`；启动回滚、helper 与 Ctrl-C 路径不再忽略 shutdown 结果）。
- [x] 3.5 运行回归与负向验证，记录证据与 NOT_RUN（全量 228 passed、56 个结果全 ok；fmt/check/clippy -D warnings、openspec 127 passed、diff --check 通过；证据 evidence/arc03-bindings-exit-001.md）。

### ARC-04 统一操作状态机与幂等恢复

- [x] 4.1 先写失败测试：发送与暂停交错、同操作并发、同 ID 异文冲突、远端保存后本地写失败、传输前/后进程退出重启、结果未知恢复、网络等待期间并发控制（core `operations` 初跑缺模块退出 101；desktop `arc04_operations` 初跑两项失败：并发第二请求返回 200 而非进行中、启动恢复仍为 Running；见 evidence/arc04-operations-001.md）。
- [x] 4.2 定义统一操作模型与存储：`operation_id`、请求摘要、目标、稳定业务/传输 ID、状态机（Prepared/Running/Saved/Unknown/Failed）、远端证据和短版本提交（新增 `core/operations.rs`：`OperationRecord`/`OperationStore`/`OperationRepository`，PersistentJson format_version=1，记录版本检查 + 文件修订短提交）。
- [x] 4.3 文件/消息/群组/接力发送前持久化操作与稳定 ID；网络在事务和全局锁外执行；重试按原键返回或恢复，不生成新 ID（各操作先 `Prepared` 再 `Running`；业务内容/目标进入请求摘要，路由地址可切换；文件 transfer_id 首次随机持久化后复用；超时/未知重试按原键恢复）。
- [x] 4.4 统一桌面 `desktop-files.json`、`desktop-send.json`、`desktop-group.json`、`desktop-relay.json` 的操作管理并删除重复实现；移除跨网络等待的 `send_lock`/`file_send_lock`/`relay_lock` 临界区（统一 `desktop-operations.json`；`desktop-relay.json` 升 v2 仅记录；启动显式拒绝旧分域文件；删除旧校验/重放实现与 `send_lock`/`file_send_lock`；relay 仅在短本地读改写锁内重读合并）。
- [x] 4.5 对账文件操作与 `files.sqlite` 远端证据：本地提交失败进入 Unknown/待核对，明确权威记录与启动恢复规则（`TransferSummary.final_digest` 证据；`files.sqlite` 为本地提交权威；远端成功后本地提交失败进入 Unknown+远端摘要/epoch；重试/启动恢复先对账 `files.sqlite`，缺失时按证据补齐，无证据保持 Unknown 不重发）。
- [x] 4.6 补齐并发/崩溃/恢复测试与证据（core 2 项 + desktop 2 项新增，既有 snapshot 9 项适配；全量 233 passed、58 个结果全 ok；fmt/check/clippy -D warnings、openspec 127 passed、diff --check 通过；证据 evidence/arc04-operations-001.md）。

### ARC-05 数据库单写、读写分离与分页查询

- [x] 5.1 先写失败测试：只读无副作用、单写队列满载/失败回滚、事务边界、同时间戳分页、重复投递计数、未读筛选、并发读写（`storage_pagination_queue` 初跑缺新契约退出 101；实现后 5 项通过；desktop `arc05_inbox` 通过；见 evidence/arc05-sqlite-pagination-001.md）。
- [x] 5.2 将消息/文件 SQLite 写入收敛到有界单写队列与短事务；查询使用只读连接；启动初始化与普通读路径分离；异步热路径移除同步数据库调用（`SqliteWriter` 有界 sync_channel 单工作线程 + `SqliteReader` 只读连接；MessageStore/FileDatabase 统一接入；节点消息/群组/文件接收与桌面读写热路径经 `spawn_blocking`）。
- [x] 5.3 拆分 `files.rs` 为领域状态机、SQLite 仓储和磁盘文件操作；移除 `Mutex<Connection>` 对外暴露与同步阻塞调用（拆为 `files/{mod,domain,repository,disk}.rs`；`FileDatabase` 持有 writer/reader；保留异步封装与 `spawn_blocking` 文件接收）。
- [x] 5.4 会话列表改为稳定游标分页、按页批量取参与者和聚合计数；草稿和总数分离；桌面收件箱移除全量会话加载后内存筛选（`list_conversations_page` 3 个固定读批次、`conversation_totals`、`conversation_messages` 批量读取；桌面 `InboxQuery` 数据库侧过滤分页与草稿/总数分离）。
- [x] 5.5 验证单页查询次数固定、内存和延迟改善，记录证据与未测项（测试断言每页读批次恒为 3；全量 240 passed、60 个结果全 ok；fmt/check/clippy -D warnings、openspec 127 passed、diff --check 通过；大规模内存/延迟基准与断电等 NOT_RUN 记录在证据中）。

### ARC-06 节点预算、统一监听与调度接入

- [x] 6.1 先写失败测试：两个已授权发送端反序/交错建连、取消与超时、并发预算不随会话数放宽、暂停/退出额度归零、小消息不被大文件饥饿（`arc06_runtime` 先写入，首次定向运行 1 通过/2 失败并修正测试夹具后 3 项通过；另修复 2 个旧超时测试辅助负载预算；见 evidence/arc06-runtime-budget-001.md）。
- [x] 6.2 让 `NodeRuntime` 独占唯一 `LoadControl`/`TrafficScheduler`/监听资源；文件、群组、消息和接收路径显式接收运行时上下文；删除按请求新建控制器与硬编码并发值（`RuntimeContext` + Arc 共享 `NodeRuntime`，桌面 `runtime_engine` 唯一实例；节点消息/群组/文件发送接收与 CLI/bench 均显式持有上下文）。
- [x] 6.3 将文件传输 API 收敛为单一服务 + `TransferOptions`；删除直发版本、`ConnectionIo::direct`、组合式 `_with_*` 包装和 `dispatch_fixed_group` 直发包装；更新 CLI/桌面/测试/bench 调用方（`FileTransferService::send/resume/receive/receive_from_offer`；群组单一 `dispatch_fixed_group`；架构守卫校验）。
- [x] 6.4 实现单一数据监听接受者：按已验证身份、票据和传输上下文分派任务；增加握手阶段准入上限；删除多个任务同时 accept 同一监听器的路径（`DataAcceptor` 单接受循环 + 握手并发上限 8 + `DataRouter` 按 transfer_id/对端证书指纹路由；接收任务不再持有 TcpListener）。
- [x] 6.5 将连接、排队、在途字节、文件槽位和磁盘工作纳入节点/设备/任务预算；取消、超时、暂停和退出时全部归还（NodeBudget 增连接/磁盘作业上限，`ConnectionPermit`/`DiskJobPermit` RAII；接收 digest 使用 disk permit；取消/退出预算归零测试通过；发送端全量磁盘作业细化记 NOT_RUN）。
- [x] 6.6 运行并发/预算/恢复测试并记录证据（全量 244 passed、62 个结果全 ok；fmt/check/clippy -D warnings、openspec 127 passed、diff --check 通过；证据 evidence/arc06-runtime-budget-001.md）。

### ARC-07 HTTP 与运行时生命周期资源控制

- [x] 7.1 先写失败测试：慢 HTTP 客户端、并发连接/请求上限、请求超时、运行中启动/停止冲突、退出期间新请求、强制超时、端口释放和任务排空（`arc07_http_lifecycle` 首次运行 2 通过/1 失败，发现 503 被映射为 500 的真实缺陷并修复，3 项通过；见 evidence/arc07-http-lifecycle-001.md）。
- [x] 7.2 为 HTTP 服务增加受跟踪连接与任务集合、全局连接/在途请求上限、请求截止时间和请求体上限；文件握手单独准入（`JoinSet` + 连接/请求 Semaphore 32/16，总请求截止 2s，408/413/503；HTTP 限额与 ARC-06 数据握手准入隔离）。
- [x] 7.3 移除 `runtime_start` 中持有 `state.runtime` 锁跨越 await 的路径；拆分身份加载、监听绑定、文件管理器打开等操作到锁外（`starting` 短锁占位 + `runtime_start_prepare` 锁外全部准备与回滚，成功后短锁提交任务）。
- [x] 7.4 统一退出编排：停止接单、通知运行时、排空 HTTP/业务任务、超时强停、释放句柄、返回明确退出码；所有后台任务纳入监督，不无上限 spawn（drop listener → `stop_desktop_runtime` → HTTP JoinSet 1s 排空/强制 abort → 再停启动中的运行时 → NodeRuntime shutdown → 130 或 1；discovery 任务纳入 RuntimeHost 监督）。
- [x] 7.5 记录跨平台测试证据与 NOT_RUN（全量 248 passed、63 个结果全 ok；fmt/check/clippy -D warnings、openspec 127 passed、diff --check 通过；证据 evidence/arc07-http-lifecycle-001.md）。

## 2. 应用层与适配层收敛

### ARC-08 共享应用服务层

- [x] 8.1 先写应用层行为/合同测试：调用者上下文、目标解析、信任校验、操作幂等、结果分类在桌面与 CLI 的相同输入下保持一致；不存在隐式授权路径（`core/tests/app_service.rs` 初跑缺 `app` 模块退出 101；实现后 3 项通过，覆盖 Fake Binding/Operation/Clock 端口、Desktop/Cli 调用者同输入一致错误分类、自目标/零标识拒绝、操作准备/重放/冲突/进行中/状态分类、真实 SQLite 合同与授权失败不写操作记录；见 evidence/arc08-app-service-001.md）。
- [x] 8.2 建立共享应用服务层：定义调用者上下文、操作 ID/结果分类/错误分类、目标解析和授权复核；保留协议层身份与端点校验（新增 `core/src/app/`：`CallerContext`/`CallerKind`、`AppError`/`AppErrorKind`/`AppResult`/`ResultClass`/`Classified`、`TargetSelector`/`TrustPolicy`/`ValidatedTarget`、`BindingPort`/`OperationPort`/`Clock` 小端口与 `AppService`；显式调用者身份与目标/停止信任/撤销复核，保留业务会话协议身份端点校验）。
- [x] 8.3 按纵向用例迁移：文件发送/暂停/恢复/对账 → 文本消息与回执 → 群组发送/成员 → 配对/设备信任 → 接力/通知；每步删除对应重复逻辑（`app/files.rs` 统一发送/暂停/恢复/对账/接收/文件查询绑定；`app/messages.rs` 建会话/发送/会话消息处理；`app/groups.rs` 群发/成员存取；`app/bindings.rs` 信任/撤销/配对确认/目标解析；`app/relay.rs`、`app/notices.rs`、`app/members.rs`、`app/inbox.rs` 统一接力/公告/成员权限/已读操作；删除桌面与 CLI 对应手写状态机与文件/数据库读写）。
- [x] 8.4 桌面 HTTP、CLI、无头节点、移动适配器改为只调用应用服务；删除适配层直接数据库访问、绑定文件读写、重复目标/信任校验和手写状态机（桌面路由经 `state.app` 处理文件/消息/群组/绑定/接力/公告/成员/收件箱操作与查询，运行连接经 `app.receive_file_from_offer`/`handle_session_message`，无 `MessageStore::open`/`FileManager::open`/绑定与操作仓储直接调用；CLI pair/node/send/send-group/group/console/file 与 mobile 均经 `AppService`；架构守卫校验收敛边界；桌面本地 UI 投影偏好/助手/联系人持久化留待 ARC-09 桌面拆分统一迁移）。
- [x] 8.5 使用假端口/内存适配器写单元测试、真实 SQLite 写合同测试，记录证据（Fake `BindingPort`/`OperationPort`/`Clock` 单元测试与真实 SQLite/`files.sqlite` 合同测试通过；架构守卫 8 项通过；全量 64 个 test result 全通过、合计 252 passed；fmt/check/clippy -D warnings、openspec 127 passed、diff --check 通过；证据 evidence/arc08-app-service-001.md）。

### ARC-09 桌面拆分与状态/校验简化

- [x] 9.1 先写安全与行为回归测试：loopback、Host/Origin/令牌、写前权限复核、安全头、鉴权错误、状态投影与原有行为一致（新增 `desktop/tests/arc09_desktop_split.rs` 4 项：首次运行 2 失败/1 通过，发现 `GET /api/v1/files/events` 缺少令牌鉴权真实缺陷并修复，偏好测试夹具默认值改为非默认后 3 项通过；随后补强类型未知字段/类型错误/截断 JSON 不泄露输入与旧别名 404 测试共 4 项；见 evidence/arc09-desktop-split-001.md）。
- [x] 9.2 拆分 `asend-desktop/src/main.rs` 为 HTTP 安全/服务器、路由与映射、静态资源、运行时宿主、状态仓储/应用适配等模块；主入口只保留装配（main.rs 44 行仅模块声明/重导出与 tokio main；拆为 `assets/config/http/server/routes/runtime/state/requests/preferences/assistant/entry/projections/messages_api/files_api/notices_api/pairing_api/relay_api/util/prelude`；路由/处理器/运行时/HTTP 请求读取与退出编排各归其模块）。
- [x] 9.3 以强类型请求/响应结构体和统一反序列化替换散落的手写字段闭集、长度、枚举、十六进制校验助手，保留错误码与脱敏日志（新增 `requests.rs`：`#[serde(deny_unknown_fields)]` 请求体、`Hex16`/`Hex32`/`JsonAddr`/`Nullable*` 类型、统一 `parse_request` 错误分类（不拼接输入值）、`QueryParams`、`ErrorEnvelope` 与消息/文件/群组/绑定响应结构体；删除 `validate.rs` 旧手写字段/长度/十六进制助手，各处理器改为统一反序列化并保留原错误码）。
- [x] 9.4 将桌面各 JSON 状态迁移到统一持久化/应用服务仓储，删除重复原子写代码；集中路由、文件名、默认限制与超时常量（新增 core `app/{preferences,contacts,assistant}.rs`，将偏好/联系人/助手文档持久化及锁迁入 `AppService`，连同 ARC-08 的接力/公告/成员/收件箱/操作/绑定/数据库边界，桌面模块不再使用 `PersistentJson`/`PersistError`；`config.rs` 集中限制/超时/旧文件拒绝清单与全部路由常量，文件名与格式版本归各应用服务域）。
- [x] 9.5 删除面向旧实现细节的测试与死代码，运行安全与行为回归并记录证据（删除旧 `/api/snapshot` 兼容别名与 200 兼容断言，改为 404 契约；删除 `validate.rs`、`state_repo.rs`、桌面 `contacts.rs` 与未使用助手校验/持久化函数；架构守卫新增拆分/强类型请求/统一状态持久化断言 9 项通过；全量 65 个 test result 全通过、合计 257 passed；fmt/check/clippy -D warnings、openspec 127 passed、diff --check 通过；证据 evidence/arc09-desktop-split-001.md）。

## 3. 组件化、裁剪与长期守护

### ARC-10 端口与 SQLite 适配器分离

- [x] 10.1 定义按消费者拆分的小端口：`ConversationQuery`、`DeliveryCommit`、`TransferStore`、`TransferOperations`、`BindingRepository`、`Clock` 等；补内存与 SQLite 合同测试（新增 core `storage/ports.rs`：`ConversationQuery`/`ConversationCommit`/`DeliveryQuery`/`DeliveryCommit`/`GroupRepository`/`MessageStore`/`MessageStoreFactory` 与 Arc 透传；core `files/mod.rs`：`TransferStore`/`TransferOperations`/`TransferFactory`；core `app/mod.rs`：`BindingRepository`/`OperationPort`/`Clock` 与注入的 `MessageStoreFactory`/`TransferFactory`；原 `BindingRepository` 具象文件仓储改名 `JsonBindingRepository`。新增 `asend-store-sqlite/tests/ports_contract.rs` 3 项，内存与 SQLite 对同一会话/投递/群组、绑定/时钟、文件传输合同执行相同断言；另将 schema/队列/事务耐久测试迁入适配器 crate）。
- [x] 10.2 将 SQLite 实现移入独立适配器模块/crate；领域、应用和运行时移除 `rusqlite`、`Connection`、SQL 字符串和 `StorageError::Sqlite(String)`；驱动诊断留在适配器（新增 workspace crate `asend-store-sqlite`：`message_store.rs`/`file_manager.rs`/`file_repository.rs`/`schema.rs`/`sqlite_io.rs` 持有全部 rusqlite、schema SQL、PRAGMA、事务与有界队列；core 删除 `storage/{sqlite,schema,sqlite_io}.rs` 与 `files/repository.rs`，`StorageError::Sqlite(String)` 改中性 `StorageError::Storage(String)`；core 正常依赖移除 rusqlite，SQLite 错误转换与驱动诊断只存在于适配器）。
- [x] 10.3 将 `files.rs` 的 SQLite 访问与绑定存储改为经端口注入；各程序入口作为 composition root 创建具体适配器；耐久性/事务测试只针对真实 SQLite（`AppService` 改为 `open`/`with_ports` 接收 `JsonBindingRepository`/`OperationRepository`/`SqliteMessageStoreFactory`/`SqliteTransferFactory`，删除 core `AppService::from_data_dir` 与直接文件路径访问；CLI、desktop、mobile 入口分别在 `open_app`/`MobileInstance::open` 装配具体适配器，bench 直接创建 JSON/SQLite 适配器；`files.rs` 的清单/事件/绑定/关联/本地提交全部经 `TransferStore`/`TransferFactory` 端口；真实 SQLite 耐久/队列/schema/排他锁测试集中到适配器 crate，内存适配器只用于合同测试）。
- [x] 10.4 用 `cargo metadata`/`cargo tree` 增加依赖方向检查，替代仅源码字符串断言；记录证据（`architecture.rs` 新增 `dependency_graph_keeps_sqlite_adapter_separate_from_core`，调用 `cargo metadata --no-deps --offline` 断言 core 正常依赖无 rusqlite/适配器、适配器依赖 core+rusqlite、四个入口 crate 依赖适配器且不直接依赖 rusqlite；新增 core 源码无 SQLite/SQL 记号扫描、适配器持有 schema/SQL/有界 IO 检查与端口声明/实现检查；`cargo tree` 复核 core 树无 rusqlite、适配器树含 core+rusqlite；全量 69 个 test result 全通过、合计 264 passed，fmt/check/clippy -D warnings、openspec 127 passed、git diff --check 通过；证据 `evidence/arc10-ports-sqlite-adapter-001.md`）。

### ARC-11 纯协议与最小内核边界

- [x] 11.1 先补协议边界测试与依赖断言；抽离纯协议逻辑边界，确认不持有 socket、SQLite、文件系统或运行时 I/O（先向 `architecture.rs` 写入 `protocol_crate_is_pure_zero_dependency_codec_boundary` 与 `kernel_crate_owns_domain_ports_errors_without_infrastructure_adapters` 2 项失败测试，初跑 missing crate；新增零依赖 `asend-protocol` crate，迁入原 `core/src/protocol/mod.rs` 全部 codec/帧校验/消息编解码/逻辑通道，core 删除 `protocol` 模块且不保留 re-export；将 wire codec 与 contract vectors 测试迁至 `asend-protocol/tests/` 独立运行 11 项；扫描确认无 socket/fs/sync/thread/tokio/rusqlite/rustls；全部 `asend_protocol` 调用方直接更新）。
- [x] 11.2 建立最小内核/领域边界：主体、端点、授权、预算、生命周期、证据、小端口与领域错误；TLS 证书解析/网络适配移出内核（新增 `asend-kernel` crate，仅依赖 `asend-protocol`/`blake3`/`getrandom`/`serde`/`serde_json`；迁入 `Subject`/投递/会话/群组领域类型与 `StorageError`、`ConversationQuery`/`ConversationCommit`/`DeliveryQuery`/`DeliveryCommit`/`GroupRepository`/`MessageStore`/`MessageStoreFactory`、`FileManifest`/`ManifestEntry`/`TransferState`/`FileError`/`TransferStore`/`TransferOperations`/`TransferFactory`、`LoadControl`/`NodeBudget`/`ShutdownController`/`Lifecycle`/`LoadError`、`CreditWindow`、`BindingStore`/`BindingState`/`PairingSession`/`PairingError`、`EndpointIdentity` 纯数据/`IdentityError`/ALPN 常量、`OperationRecord`/`OperationStore`/`OperationState`/`OperationError`、`PersistError`、`BindingSnapshot`、`BindingRepository`/`OperationPort`/`OperationMutation`/`Clock`/`SystemClock` 与 `config`；TLS 证书生成/解析/校验/TLS 配置留在 core `identity.rs`，网络配对留在 core `pairing.rs`，JSON 仓储留在 core `persist.rs`/`binding_repository.rs`/`operations.rs`，文件系统 staging 留在 core `files/disk.rs`；新增 `asend-kernel/tests/domain_kernel.rs` 3 项纯域/授权/预算/证据测试）。
- [x] 11.3 仅在出现独立编译/依赖裁剪/独立测试收益时拆出 `asend-protocol`、`asend-kernel`、可选 `asend-store-sqlite` 等 crate；不保留兼容 re-export，直接更新调用方（新增 `crates/asend-protocol` 与 `crates/asend-kernel` workspace 成员，均提供独立编译/测试收益；core 删除原 `src/{protocol,storage,load,credit,config}` 模块、`files/domain.rs`，identity/pairing/operations/persist/binding_repository/app 仅保留文件/网络/JSON 适配器与仓库，不保留任何兼容 re-export；workspace 所有调用方与测试直接改用 `asend_protocol`/`asend_kernel` 导入，`Cargo.lock` 更新）。
- [x] 11.4 验证依赖树与最小构建，记录证据（`cargo tree -p asend-protocol --edges normal` 仅自身零依赖；`cargo tree -p asend-kernel --edges normal` 仅 protocol/blake3/getrandom/serde/serde_json 及其传递依赖，无 tokio/rustls/x509/rcgen/sha2/time/rusqlite；`cargo tree -p asend-core --edges normal --depth 1` 含 protocol+kernel；`cargo build -p asend-protocol -p asend-kernel --locked --offline` 退出 0；架构 15 项通过；全量 74 个 test result 全通过合计 269 passed，fmt/check/clippy -D warnings、openspec 127 passed、git diff --check 通过；证据 `evidence/arc11-protocol-kernel-001.md`）。

### ARC-12 构建能力裁剪与配置化

- [x] 12.1 定义构建能力矩阵（minimal/messaging/transfer/headless/desktop/mobile）和强类型配置/配置来源校验规则（新增 kernel `BuildProfile`/`Component`/`SecurityGuarantee`/`BUILD_PROFILES` 与 `summary_line`，六 profile 组件与安全保证矩阵；新增 `ConfigSource` 仅允许 Default/Cli、拒绝 Environment/File，`RuntimeConfig::validate` 与 `RuntimeKey`/`RuntimeOverrides` 校验非法/越界/重复/未知键；新增 `CapabilityProfile` 强类型业务能力与 `DesktopHttpConfig::DEFAULT/validate`；集中业务时间/容量默认常量；`NodeSnapshot`/`read_snapshot` 移入 kernel 纯端口；启动入口 CLI `capabilities`/`config-check`、desktop `capabilities`、mobile `BUILD_PROFILE`/`capability_summary` 与示例入口；先写 kernel/CLI/desktop/mobile/architecture 失败测试并以缺失 API/功能失败，实现后通过）。
- [x] 12.2 实现可选组件 feature 裁剪与启动入口；确保 TLS 身份校验、绑定/撤销和持久化安全语义在所有正式配置中保留；移除业务路径散落默认值（`asend-core` default/full/network/messaging/transfer/headless 与可选 tokio/rustls/rcgen/x509/sha2/time/blake3，按 feature 门控模块并新增无 transfer 的 `open_local` 组合；`asend-store-sqlite` default transfer/文件模块与 tokio 可选；CLI minimal/messaging/transfer/headless、desktop desktop、mobile mobile、bench bench features 与 cfg 启动入口；安全关键 identity/bindings/persist/data_dir/binding_repository/operations 无 feature 关闭分支且架构守卫禁止安全 opt-out feature；app/desktop/CLI/bench/sqlite 业务默认统一到 kernel config/CapabilityProfile 并加扫描守卫；裁剪 feature 下 pairing/business_session 20 项与 mobile 3 项回归通过）。
- [x] 12.3 独立构建每个目标并对比依赖树、二进制体积、构建时间、冷启动与 RSS；注意 workspace feature 合并污染并记录证据（每个目标独立 CARGO_TARGET_DIR + `-p --no-default-features --features --locked --offline --release`：minimal 5.22s/471,872B/22 包含 0 网络/SQLite；messaging 41.67s/8,157,736B/81 包；transfer 43.83s/9,153,456B/81 包；headless 45.30s/9,393,776B/81 包；desktop 53.14s/10,569,432B/81 包；mobile 34.59s/3,579,824B/32 包含 SQLite 无 tokio/TLS；记录 capabilities 与常用只读入口冷启动/RSS：minimal 2.27ms/1,920KB、messaging 6.11ms/4,032KB 与 6.36ms/6,144KB、transfer 5.15ms/4,032KB、headless 5.25ms/4,032KB、desktop 4.65ms/4,032KB、mobile 1.97ms/2,688KB；明确记录 workspace 统一 feature 污染与独立 target 验证方法；全局 279 passed，fmt/check/clippy -D warnings、openspec 127 passed、git diff --check 通过；证据 `evidence/arc12-build-profiles-001.md`）。

### ARC-13 架构守护、基线与收尾清理

- [x] 13.1 增加/完善自动化架构检查与 CI 规则：真实依赖方向、适配层边界、禁止新增直发包装器、最小 feature 构建（新增 `scripts/ci-check.sh`：fmt/check/clippy -D warnings/architecture/六目标独立 feature check/cargo tree 禁止依赖/全量测试/openspec；新增 `.github/workflows/ci.yml` 固定 rust 1.96.0 调用 ci-check 与 baseline；`architecture.rs` 扩至 21 项，新增真实 `cargo tree` 依赖图守护 `independent_profile_dependency_trees_trim_components`、CI/文档守卫 `ci_rules_baseline_and_architecture_docs_are_checked_in`、死代码/旧直发包装器扫描 `dead_code_and_legacy_wrappers_are_removed_from_sources`；先写失败测试初跑 2 failed/19 passed 后通过）。
- [x] 13.2 建立可重复基线：分页查询次数/内存、并发预算回收、大文件稳态 RSS、退出排空与端口释放（新增 `scripts/baseline.sh` 与 `asend-store-sqlite/tests/baseline_pagination.rs`；复现分页 120 会话/20 条分页→6 页、每页固定 3 读批次/共 18 次查询、RSS 增量 192KB；`arc06_runtime` 3 项并发预算回收/路由；`arc07_http_lifecycle` 3 项 HTTP 限制、退出排空与端口释放；`asend-bench m0-accept` 16MiB 文件+20 消息单轮 file_ms=5540、failures=0、P50=282µs/P95=435µs/P99=542µs、RSS samples=571 min=4548KB/max=7812KB/avg=7454KB/HWM=8004KB；基线脚本退出 0）。
- [x] 13.3 清理剩余死代码、废弃导出、旧测试与旧文档路径；更新 ADR/架构文档、存储/协议/构建版本记录和回退说明（删除 `app/groups.rs` 的 `#[allow(dead_code)] fn _unused` 及无用导入、bench `M0.1 scaffold` 文案、tests/support 无效变量与 `ports_contract.rs` `#![allow(dead_code)]`；删除重复旧文档路径 `docs/asend/` 与 `docs/asend_OpenCode开发指南.md`；新增 `docs/architecture.md`（crate/依赖/feature 矩阵、安全不变量、配置规则、SQLite user_version=1/JSON 格式版本/协议 1.1 候选版本记录、CI/基线、无兼容与回退说明）；新增 `docs/adr/ADR-005-architecture-governance.md` 并修订 ADR-001/002/003/004 的旧路径/单连接 Mutex 描述）。
- [x] 13.4 运行完整适用检查与 openspec strict，记录未执行的平台/双机/断电/基准 NOT_RUN 与下一步（执行 `./scripts/ci-check.sh` 与 `./scripts/baseline.sh` 均退出 0；fmt/check/clippy -D warnings、architecture 21 项、六目标 feature check、minimal/mobile cargo tree、全量 79 个 test result 全 ok 合计 283 passed、openspec --all --strict 127 passed、git diff --check 通过；GitHub Actions 托管 runner/Windows/macOS/非 root/真实掉电/ENOSPC/EIO/Android/iOS/浏览器/Tauri/双机/弱网/独立实现/长时高并发 RSS 与正式规模基准 NOT_RUN；证据 `evidence/arc13-governance-closeout-001.md`；下一步：评审后提交/归档 arch-governance，真实环境验收单独立卡）。
