# arc09-desktop-split-001

2026-12-25，仓库 HEAD `d597267`，工作目录 `/mnt/e/projects/asend`，任务：ARC-09 桌面拆分与状态/校验简化。工具链 rustc/cargo 1.96.0、OpenSpec 1.3.1、Linux（root）。

## 安全与行为回归测试与首次失败

新增 `crates/asend-desktop/tests/arc09_desktop_split.rs`（最终 4 项）：

- `desktop_security_loopback_auth_headers_and_all_api_routes_require_token`：非 loopback `--bind` 在数据目录处理前以退出码 2 拒绝；所有 `/api/v1/*` GET 路由（含 `files/events`）无令牌必须 401 `UNAUTHORIZED`；错误 Host/Origin、错令牌、缺 Origin、错方法分别返回 403/401/403/405；成功与错误响应均带完整安全头（CSP、X-Frame-Options、nosniff、Referrer-Policy、COOP/CORP、Cache-Control）；响应正文不泄露令牌；`files/events` 鉴权后返回预期投影。
- `desktop_write_permission_is_rechecked_before_any_persisted_side_effect`：偏好/公告/接力设置写入在缺少/错误 Origin 或错误令牌时返回 403/401，且在权限复核前不创建任何状态文件；合法写入成功并保留 `format_version`/`storage_revision`；非法 JSON 体返回原错误码。
- `desktop_state_projections_and_validation_error_codes_remain_stable`：预置消息库后 snapshot/inbox/directory/flows/hosting/recovery/devices/preferences/notices 投影字段稳定且不泄露正文/令牌；偏好、公告、成员、消息、群组、接力、文件、收件箱、配对邀请、运行时启动的空体及查询参数错误保留原 400 错误码。
- `desktop_typed_requests_reject_unknown_fields_and_do_not_echo_input_secrets`：未知字段、字段类型错误、截断 JSON 返回对应 400 错误码与脱敏消息，不在错误正文中回显输入值；旧 `/api/snapshot` 别名返回 404。

首次运行 2 失败/1 通过：`GET /api/v1/files/events` 未校验令牌直接返回 200（真实鉴权缺陷），修复为统一要求会话令牌并返回 401；写入权限用例的偏好夹具误用与默认偏好完全相同的值导致 revision 保持 0，改为非默认音量后通过。首次失败与修复均保留在测试记录中，未放宽安全断言。

## 实现变更

- 9.2 桌面模块拆分（`crates/asend-desktop/src/`）：
  - `main.rs` 从 5621 行收敛为 44 行，仅保留模块声明、内部重导出与 `#[tokio::main]` 调用 `entry::run_cli`。
  - `assets.rs`（静态资源）、`config.rs`（路由常量/限制/超时/旧文件拒绝清单）、`entry.rs`（CLI 参数与只读快照入口）、`server.rs`（loopback 校验、监听、连接/请求 Semaphore、JoinSet 排空与退出码）、`http.rs`（响应/安全头、错误映射、令牌比较、写前权限复核、请求读取与限额）、`routes.rs`（请求解析、Host/Origin/令牌检查与路由映射）、`runtime.rs`（运行时宿主、启停/信任/撤销、连接接受与停止编排）、`state.rs`（ServerState）、`requests.rs`（强类型请求/响应与统一反序列化）、`preferences.rs`/`assistant.rs`/`messages_api.rs`/`files_api.rs`/`notices_api.rs`/`pairing_api.rs`/`relay_api.rs`/`projections.rs`/`util.rs`/`prelude.rs`。
- 9.3 强类型请求/响应与统一反序列化：
  - `requests.rs` 定义 `#[serde(deny_unknown_fields)]` 请求结构和 `parse_request` 统一入口；错误按 `serde_json::Error::classify` 映射为固定脱敏消息（不包含输入值）。
  - 引入 `Hex16`/`Hex32`/`JsonAddr`/`NullableString`/`NullableU64`/`NullableHex16` 反序列化类型；保留操作 ID、非零 ID、长度、枚举、地址、文本范围校验和原错误码。
  - `ErrorEnvelope`、`MessageSendResponse`、`FileSendResponse`、`FileActionResponse`、`GroupSendResponse`、`BindingsResponse` 替代对应散落 JSON 构造；`QueryParams` 统一查询参数解析。
  - 删除 `validate.rs` 旧字段闭集/长度/十六进制/枚举校验助手；各处理器改用 `parse_*` 统一入口。
- 9.4 桌面状态统一持久化与常量集中：
  - 新增 core `app/preferences.rs`（偏好默认值/校验/修订冲突/版本化持久化与锁）、`app/contacts.rs`（联系人校验/原子保存与失败回滚/生成头像投影）、`app/assistant.rs`（助手草稿文档校验/版本化持久化）；`AppService` 增加偏好与联系人锁，桌面偏好/联系人/助手不再直接打开 JSON 文件或使用 `PersistentJson`/`PersistError`。
  - 桌面 `config.rs` 集中全部 `/api/v1/*` 路由常量、HTTP 限制（16 KiB 正文、8 KiB 头、32 连接、16 在途请求）、请求/排空超时、运行时停止超时与旧分域文件拒绝清单；状态文件名与格式版本归属各 core app 持久化模块。
  - `state_repo.rs` 移除（仅余旧文件拒绝检查并入 `server.rs`）。
- 9.5 清理与守护：
  - 删除旧 `/api/snapshot` 兼容路由别名及 200 兼容断言，改为显式 404 契约；删除桌面 `contacts.rs`、`validate.rs`、`state_repo.rs`、未使用助手校验/持久化函数。
  - `crates/asend-core/tests/architecture.rs` 新增 `desktop_is_split_into_modules_with_typed_requests_and_unified_state_persistence`（主入口只装配、模块清单、禁止桌面直接 `PersistentJson`/旧校验助手、请求 `deny_unknown_fields`/`parse_request`/hex/响应/查询结构、路由常量集中、偏好/联系人/助手归属 core app）；既有架构守卫改为聚合桌面全部模块源码。
- 依赖说明：`asend-desktop` 新增 `serde = { version = "1", features = ["derive"] }`（工作区已存在并锁定，无新 crate，离线构建；用途：强类型请求/响应 derive 反序列化，替代手写 JSON 字段解析；许可证 MIT/Apache-2.0；未引入默认运行期服务或平台依赖）。

## 通过验证

| 命令 | 退出码 | 结果 |
| --- | --- | --- |
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --all-targets --locked --offline` | 0 | 通过 |
| `cargo clippy --workspace --all-targets --locked --offline -- -D warnings` | 0 | 无警告 |
| `cargo test --workspace --locked --offline --no-fail-fast` | 0 | 65 个 test result 全通过，合计 257 passed，0 failed |
| `openspec validate --all --strict` | 0 | 127 passed，0 failed |
| `git diff --check` | 0 | 无空白错误 |

定向覆盖：新增 `arc09_desktop_split` 4 项；架构守卫 9 项；既有 snapshot 9 项、`arc02`～`arc07` 桌面测试、CLI 30 项、core 全量回归通过。

## 未测项（NOT_RUN）

- Windows/macOS 实机桌面服务、循环地址绑定、端口/信号/句柄清理与退出码复验。
- 非 root 用户权限、真实掉电/强制终止、ENOSPC/EIO 注入恢复。
- 真实浏览器（DOM/CSP 行为）与 Tauri/WebView 宿主安全复验（本轮仅 HTTP 原始请求与既有静态/前端契约测试）。
- 高并发长时间连接/任务/内存压力与外置安全扫描/渗透测试。
- 真实双机、弱网、独立实现互通、移动真机与性能基准。

## 回退与下一步

- 回退：恢复拆分前单文件 `asend-desktop/src/main.rs` 与桌面 `contacts.rs`/`validate.rs`/`state_repo.rs`，删除新增拆分模块与 `requests.rs`，删除 core `app/{preferences,contacts,assistant}.rs` 及 `AppService` 对应锁并恢复桌面直接持久化，恢复 `/api/snapshot` 兼容路由与旧测试断言、移回 serde 依赖；状态格式版本未变化，回退无需数据迁移，回退前保留数据目录一致性备份。
- 下一步：按顺序推进 **ARC-10：端口与 SQLite 适配器分离**。
