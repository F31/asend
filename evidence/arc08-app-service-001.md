# arc08-app-service-001

2026-12-25，仓库 HEAD `d597267`，工作目录 `/mnt/e/projects/asend`，任务：ARC-08 共享应用服务层。工具链 rustc/cargo 1.96.0、OpenSpec 1.3.1、Linux（root）。

## 行为测试与首次失败

新增 `crates/asend-core/tests/app_service.rs`（最终 3 项）：

- `caller_context_target_trust_and_operations_match_across_adapters`：使用内存 `FakeBindings`、`FakeOperations`、`FakeClock` 端口，验证桌面与 CLI `CallerContext` 对同一目标输入返回相同信任/解析错误（未信任 `NOT_TRUSTED`、撤销 `REVOKED`、自目标 `INVALID_TARGET`、零调用者 `INVALID_CALLER`），显式注册策略不会隐式变成已信任；验证操作准备/认领/已保存重放/同键异文冲突/进行中冲突和 `ResultClass` 分类一致，HTTP/CLI 错误状态映射稳定。
- `message_send_authorization_is_identical_for_desktop_and_cli_callers`：相同身份/目标/文本/操作 ID 在 Desktop 与 CLI 调用者下经 `AppService::send_message` 返回同一 `Forbidden/NOT_TRUSTED` 错误，且未写入操作记录；不存在隐式授权路径。
- `real_sqlite_contract_for_conversations_groups_and_file_operations`：真实 `DataDir`/`messages.db`/`files.sqlite` 合同测试，覆盖信任写入、会话创建与重复 operation ID 冲突、草稿/分页查询、群组保存/读取/撤销成员、文件暂停/恢复操作持久化与重放、`files.sqlite` 权威证据启动对账。

首次执行 `cargo test -p asend-core --test app_service --locked --offline --no-fail-fast` 退出码 101：`unresolved import asend_core::app`（共享应用层与契约尚未建立）。实现后上述 3 项通过；同时新增架构守卫 `shared_application_service_owns_authorization_and_adapters_are_thin`，并更新旧操作仓储守卫为应用层所有权。

## 实现变更

- 新增共享应用层 `crates/asend-core/src/app/`：
  - `mod.rs`：`CallerContext`/`CallerKind`、`AppError`/`AppErrorKind`/`AppResult`、`Classified`/`ResultClass`、`TargetSelector`/`TrustPolicy`、`AppService` 与 `BindingPort`/`OperationPort`/`Clock` 小端口（`BindingRepository`/`OperationRepository` 实现端口；假端口用于行为单元测试）；集中错误分类、`http_status`/`cli_exit_code`、调用者身份/操作 ID/选择器/normalization 校验、统一持久化与 JSON 文档读写助手。
  - `ops.rs`：统一操作查询、存在性/请求摘要冲突、初始认领、`Saved` 重放、进行中拒绝、保存/Unknown/Failed 状态收尾与状态分类。
  - `bindings.rs`：绑定快照/计数/视图、显式目标解析（已信任 Active 复核、已保存唯一/多端点选择、显式 pending 注册），`prepare_target_binding`/`activate_target_binding`、信任/撤销/配对确认/节点预置绑定；目标解析与授权复核不再散落在适配层。
  - `messages.rs`：会话创建与消息发送（调用者身份核对、目标信任、会话校验、操作幂等、稳定消息 ID、发送重试/超时、结果/Unknown 收尾）、会话消息统一处理入口。
  - `files.rs`：统一文件发送（桌面/CLI 选项、信任策略、会话/文件校验、manifest、连接与传输、发送端本地提交、Unknown + 远端证据）、暂停/恢复、启动对账（`files.sqlite` 权威证据）、接收/Offer 接收、传输与事件查询、会话绑定与文件信任记录。
  - `groups.rs`：群组发送（信任策略、操作幂等、稳定消息 ID、超时/失败状态、members/endpoint key、可选绑定持久化）、群组存取与成员撤销。
  - `relay.rs`：接力发送（调用者/信任/操作幂等、发送重试、状态映射）、入站记录、列表、操作、设置版本冲突与清空。
  - `notices.rs`：公告列表/按会话过滤、发布/确认（操作幂等与版本冲突）、操作查询、文档读取；统一公告持久化与校验。
  - `members.rs`：成员权限投影/版本/撤销拒绝与操作幂等持久化。
  - `inbox.rs`：已读操作幂等与 `desktop-inbox.json` 校验持久化，内部调用会话已读标记。
  - `query.rs`：无副作用只读快照、会话分页/总数/草稿、会话详情/历史、草稿保存、已读标记等查询与本地状态方法。
- 适配器迁移：
  - 桌面 `asend-desktop/src/main.rs`：`ServerState` 以 `app: AppService` 替代绑定/操作仓储；消息、会话、文件发送/暂停/恢复/绑定、群组发送/成员权限、配对确认/信任/撤销、接力发送/列表/设置/清空/操作/入站记录、公告列表/发布/确认/操作/会话过滤、收件箱已读、文件/事件/成员/目录/快照查询、运行连接文件接收/Offer/消息处理和启动恢复均改为调用 `state.app` 方法；删除桌面直接 `MessageStore::open`/`FileManager::open`/绑定与操作仓储读写/接力/公告/成员/收件箱持久化状态机及对应锁字段。
  - CLI `asend-cli/src/main.rs`、`file_cli.rs`：pair/node/send/send-group/group-save/show/revoke/console/send-file/receive-file 全部经 `AppService`；删除 CLI 直接数据库/绑定仓储/文件管理器/目标信任解析/群组 dispatch 手写路径；无头节点会话处理经 `app.handle_session_message`。
  - 移动端 `asend-mobile/src/lib.rs`：`MobileInstance` 持有 `AppService` 只读实例，移除直接 `MessageStore` 打开/快照；打开时验证只读快照失败仍返回封闭存储错误。
  - 架构守卫 `crates/asend-core/tests/architecture.rs`：新增共享应用层 API 与适配层薄化断言（应用层端口/用例存在；桌面/CLI/mobile 无直接数据库/绑定/操作仓储调用、无旧接力/公告/成员/收件箱持久化文件读写、桌面关键路由经 `state.app`），并调整旧操作仓储守卫为应用层所有权。
- 边界说明：桌面本地 UI 投影状态（偏好/助手草稿/联系人）仍由桌面模块按既有版本化格式读写，不含业务数据库或绑定文件访问，按 ARC-09 桌面拆分任务统一迁移；协议层身份与端点校验保持不变。

## 通过验证

| 命令 | 退出码 | 结果 |
| --- | --- | --- |
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --all-targets --locked --offline` | 0 | 通过 |
| `cargo clippy --workspace --all-targets --locked --offline -- -D warnings` | 0 | 无警告 |
| `cargo test --workspace --locked --offline --no-fail-fast` | 0 | 64 个 test result 全通过，合计 252 passed，0 failed |
| `openspec validate --all --strict` | 0 | 127 passed，0 failed |
| `git diff --check` | 0 | 无空白错误 |

定向覆盖：新增 `app_service` 3 项；架构守卫 8 项；既有桌面 snapshot 9 项（含接力/公告/成员/收件箱/文件操作/消息回环）、CLI 30 项、`arc02`～`arc07` 与 core 全量回归全部通过。

## 未测项（NOT_RUN）

- Windows/macOS 实机桌面/CLI/mobile 适配器、锁/rename/信号/端口与句柄清理复验。
- 非 root 用户权限、真实掉电/强制终止、ENOSPC/EIO 注入下的应用层恢复。
- 真实 Android/iOS 宿主 FFI、后台恢复与系统分享。
- 真实双机/弱网、独立实现互通、长时间高并发操作/接力/公告/成员压力与性能/内存基准。
- 真实浏览器 UI 交互复验（本轮为后端应用层与服务测试）。
- 桌面本地 UI 投影（偏好/助手/联系人）迁移与桌面模块拆分属于 ARC-09，不在 ARC-08 范围。

## 回退与下一步

- 回退：删除 `crates/asend-core/src/app/` 与 `tests/app_service.rs`，恢复桌面/CLI/mobile 直接仓储、数据库与各状态文件实现，移除架构守卫新增断言，还原 `WORK.md` 与任务勾选；回退会重新引入适配层重复的目标/信任校验与状态机。回退前保留现有 `data/*.json`、`messages.db`、`files.sqlite` 一致性备份。
- 下一步：按顺序推进 **ARC-09：桌面拆分与状态/校验简化**。
