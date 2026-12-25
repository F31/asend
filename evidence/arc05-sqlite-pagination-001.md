# arc05-sqlite-pagination-001

2026-12-25，仓库 HEAD `d597267`，工作目录 `/mnt/e/projects/asend`，任务：ARC-05 数据库单写、读写分离与分页查询。工具链 rustc/cargo 1.96.0、OpenSpec 1.3.1、Linux（root）。

## 失败测试（实现前）

新增 `crates/asend-core/tests/storage_pagination_queue.rs`（初版 4 项，后补文件只读无副作用 1 项）：

- 有界单写队列：容量 1 时工作线程处理一个任务、队列已满后第三个提交返回 `SqliteQueueError::Busy`；事务闭包返回错误后 SQLite 事务回滚不留部分写入。
- 只读与并发读写：缺失数据库只读打开失败且不创建文件；只读 store 的写方法返回 `StorageError::ReadOnly`；并发线程写 30 条消息时另一只读 store 持续分页/草稿/计数查询成功。
- 分页与计数：相同 `last_created_ms` 的会话按稳定游标分页无遗漏无重复；每页固定 3 次读批次（`read_query_count` 差值恒为 3）；重复投递消息在会话 `message_count` 中按 `message_id` 去重；`unread`/`direct` 过滤在 SQL 分页前完成；`conversation_totals` 独立返回过滤会话数与消息/未读总数。
- 会话消息分页：5 条相同时间戳消息使用 `before_ms`/`before_id` 游标翻页收集完整无重复。
- 文件摘要只读路径：不存在的 `files.sqlite` 查询摘要/事件返回空且不创建数据库文件。

初次运行：`cargo test -p asend-core --test storage_pagination_queue --locked --offline` 退出 101，缺少 `SqliteWriter`、`SqliteQueueError`、`ConversationFilter`、`ConversationCursor`、`list_conversations_page`、`conversation_totals` 等新契约。

实现中修复的实际问题：分页首查参数数量不匹配（无 limit 时多传参数）与 `LIMIT` 占位符错位；会话消息投递批量查询占位符编号与 `conversation_id` 占位符冲突导致 `Wrong number of parameters`；修正后测试通过。另有队列满载测试自身因容量计数调度造成阻塞、并发测试消息 ID 为零、只读断言期望空列表等夹具问题，均修正测试夹具而非修改产品逻辑迎合测试。

新增 `crates/asend-desktop/tests/arc05_inbox.rs`（1 项）并适配既有快照断言：桌面 `/api/v1/inbox` 支持 `filter/limit/before_ms/before_id`，验证跨页稳定、过滤在数据库侧生效、总数与草稿独立返回；旧全量会话加载后内存筛选路径已移除。

## 实现变更

- 新增 `crates/asend-core/src/storage/sqlite_io.rs`
  - `SqliteWriter`：单工作线程持有唯一可写连接，`sync_channel` 有界队列（默认 `SQLITE_WRITE_QUEUE_CAPACITY=64`，可在测试构造时指定），队列满返回 `Busy`，Drop 关闭队列并 join 工作线程。
  - `SqliteReader`：私有 `Mutex<Connection>` 只读连接包装，仅暴露查询方法；带 `query_count` 供验证固定读批次。
- `MessageStore`（`storage/sqlite.rs`）
  - 移除对外 `conn: Mutex<Connection>`；改为 `writer: Option<SqliteWriter>` + `reader: Arc<SqliteReader>`，derive Clone。
  - `open` 初始化 schema 后单独打开只读查询连接并校验版本；`open_read_only` 不创建 writer；所有写方法进入有界单写队列短事务；读方法全部走只读连接。
  - 新增 `ConversationFilter`、`ConversationCursor`、`ConversationPage`、`ConversationTotals` 类型；`list_conversations_page` 使用游标分页、批量参与者查询、批量聚合计数（每页固定 3 个读批次）；旧 `list_conversations` 复用同查询；`conversation_messages` 批量读取 `message_reads` 和当前页 deliveries，消除逐消息查询。
  - `conversation_totals` 独立计算会话数、总消息数、未读数；草稿仍走独立查询。
- `files.rs` 拆分为模块
  - `files/domain.rs`：`FileError`、清单/状态机类型、摘要/传输状态与枚举、资源引用等纯领域类型。
  - `files/repository.rs`：`FileDatabase`（`SqliteWriter` + 只读 `SqliteReader`，`open_with_queue_capacity`）、SQL schema、`load_row`/`update_state`/`confirmed_end`/`record_event`/`write_conversation_link`/`issue_ticket`/事务辅助、只读摘要与事件查询。
  - `files/disk.rs`：staging/output 路径、目录准备、块读写、已确认块读取、publish rename、staged digest 计算。
  - `files/mod.rs`：`FileManager` 编排、领域状态转换与异步封装；所有查询走只读连接、写状态经单写队列，移除 `Mutex<Connection>`。
  - `FileManager` 新增 async 封装（`status_async`、`create_offer_async`、`accept_on_async`、`ticket_async`、`pause_on_disconnect_async`、`cancel_async`、`resume_at_on_async`、`begin_check_async`、`complete_check_with_digest_async`、`timeout_check_async`、`commit_prepare_at_async`、`publish_rename_at_async`、`commit_finish_at_async`、`accept_resume_on_async`），文件接收异步循环改经 `spawn_blocking`。
- 异步热路径
  - 节点消息 `handle_message`/`send_envelope` 的 `receive_envelope`、`complete_local_write`、`apply_receipt` 改经 `spawn_blocking`。
  - 群组发送的 `prepare_group_outbound`、投递状态更新、回执应用与最终快照改经 `spawn_blocking`。
  - 桌面 HTTP 的会话历史、会话详情、收件箱、文件列表、目录、relay 列表改经 `spawn_blocking`；消息/群组/接力/文件发送及会话创建的数据库打开、校验、准备与文件本地提交改经 `spawn_blocking`。
- 桌面收件箱（`asend-desktop/src/main.rs`）
  - `InboxQuery` 解析 `filter/limit/before_ms/before_id`，默认 limit 50、上限 100；`inbox_json` 调用数据库过滤分页与 `conversation_totals`，草稿独立查询；响应新增 `has_more`/`next_cursor`，保持既有字段。
- 架构守卫
  - `crates/asend-core/tests/architecture.rs` 增加存储/文件模块无 `Mutex<Connection>`/`self.lock()`、使用 `SqliteWriter` 与只读连接的检查；旧迁移守卫改为覆盖 `files/mod.rs` 与 `files/repository.rs`。

## 通过验证

| 命令 | 退出码 | 结果 |
| --- | --- | --- |
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --all-targets --locked --offline` | 0 | 通过 |
| `cargo clippy --workspace --all-targets --locked --offline -- -D warnings` | 0 | 无警告 |
| `cargo test --workspace --locked --offline --no-fail-fast` | 0 | 60 个 test result 全通过，合计 240 passed |
| `openspec validate --all --strict` | 0 | 127 passed，0 failed |
| `git diff --check` | 0 | 无空白错误 |

定向测试：core `storage_pagination_queue` 5 项、`conversation_history` 2 项、`files_summary` 3 项、`schema_version` 9 项、architecture 5 项；desktop `arc05_inbox` 1 项、`snapshot` 9 项均通过。

## 未测项（NOT_RUN）

- Windows 实机文件锁、原子替换、线程/句柄关闭与清理复验。
- 非 root 用户真实目录/数据库只读权限拒绝（当前 root；已覆盖只读打开、写入拒绝与不创建缺失数据库）。
- 真实掉电/介质耐久与强制终止；SQLite `synchronous=FULL` 设置保留但未做断电验收。
- 内存峰值、延迟 P95/P99 与 throughput 基准对比：本轮仅以 `read_query_count` 验证分页固定读批次，未做前后真实负载测量；大规模会话（千级）延迟/内存数据 NOT_RUN。
- 真实磁盘满/ENOSPC/EIO 写入失败注入；队列满载使用注入阻塞任务验证，未验证真实业务高并发下队列深度分布。
- 真实双机、独立实现验收。

## 回退与下一步

- 回退：恢复 `files.rs` 单体实现与 `MessageStore`/`FileManager` 原 `Mutex<Connection>` 路径，删除 `storage/sqlite_io.rs`、`files/` 拆分模块与两份新增测试，恢复桌面 `InboxQuery`/全量列表筛选与旧架构断言；回退后重新引入同步阻塞调用、N+1 会话查询和会话消息逐条查询。恢复 `WORK.md` 本卡记录。
- 下一步：按顺序推进 ARC-06 节点预算、统一监听与调度接入。
