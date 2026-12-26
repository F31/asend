# HOST-08 平台服务主体与租户隔离

2026-12-26，任务 **HOST-08**（按 `openspec/changes/m1-hosting-grant/implementation-plan.md` 顺序；承接 HOST-07）。基线 `ca4f7b8`；分支 `main`；保留原有未跟踪 `evidence/UI-GUIDE-01/` 不动。本轮有 kernel/core/store/CLI/desktop 配置接入、测试与架构守卫改动；未提交、未推送。

## 1. 目标与边界

实现平台模式的默认关闭、显式 opt-in、独立服务主体、跨租户隔离与审计/清理隔离：

1. **默认关闭 + 显式类型化 opt-in**：平台模式默认 disabled；只接受 Default/CLI 类型化配置，环境变量/文件来源与隐式开启均拒绝。
2. **独立平台服务主体**：平台节点使用配置的独立 `service_subject`，不得等于设备所有者/注册 caller；平台服务主体即使被误加为群成员，也不得使用群主/设备所有者凭据或复用用户许可执行授权、分配、租约、撤销、清理、内容等动作。
3. **租户隔离**：平台节点注册必须匹配配置 tenant；自托管健康和事件视图默认只查询 `SelfHosted`，不泄露平台租户记录；平台运营只读查询要求显式启用、tenant 匹配且调用者等于配置服务主体；跨租户清理/事件/对象引用被拒绝。
4. **审计与清理隔离**：平台租户事件携带平台 `service_subject` 审计主体与 tenant；清理只按当前 assignment/tenant/group 过滤，不影响其他租户；store 合同覆盖跨租户 lease 拒绝。
5. **真实本地受控入口**：CLI `hosting-setup` 与桌面 `serve` 支持显式 CLI 平台参数；默认路径保持关闭。未实现远程平台控制面/公网入口。

## 2. 红灯（先写失败测试）

- **core**：新增 `crates/asend-core/tests/hosting_platform.rs`（3 项），实现前退出 **101**（缺 `HostingPlatformConfig`/`HostingPlatformOverrides`/`hosting_platform_health`/`hosting_platform_events` 等；`evidence/HOST-08/red-core-platform.log`）。
- **desktop**：新增 `crates/asend-desktop/tests/hosting_platform.rs`，默认 `serve` 仍允许注册平台节点返回 200 而期望 403 `HOSTING_PLATFORM_DISABLED`，退出 **101**（`evidence/HOST-08/red-desktop-platform.log`）。
- **CLI**：新增 `crates/asend-cli/tests/hosting_platform_cli.rs`，`hosting-setup` 不识别平台 opt-in 参数退出 **2**（`evidence/HOST-08/red-cli-platform.log`）。

## 3. 实现内容

### 3.1 kernel 类型化平台配置

`crates/asend-kernel/src/config.rs` 新增：

- `HostingPlatformConfig`：默认 `disabled()`；`explicit(tenant_id, service_subject, data_location)` 校验非零 16 字节 tenant、非零 domain/peer 服务主体、1..=128 公开标识数据位置；字段私有，仅提供 `is_enabled`/`tenant_id`/`service_subject`/`data_location` getter；禁用状态不得携带平台设置。
- `HostingPlatformKey`/`HostingPlatformOverrides`：仅支持 `ConfigSource::Default/CLI`；`ConfigSource::Environment/File` 返回 `UnsupportedSource`；重复/缺失/非法值拒绝；存在 tenant/service/data_location 时必须显式 `platform_enable=true`；CLI 参数 `--platform-enable`、`--platform-tenant`、`--platform-service-domain`、`--platform-service-peer`、`--platform-data-location`。

### 3.2 AppService 平台策略与隔离

`crates/asend-core/src/app/mod.rs`：

- `AppService` 新增默认 disabled 的 `hosting_platform` 字段与 `with_hosting_platform_config` builder。

`crates/asend-core/src/app/hosting.rs`：

- `register_hosting_node` 对 Platform 节点要求：
  - 平台模式已启用；否则 `HOSTING_PLATFORM_DISABLED`；
  - 请求 tenant 等于配置 tenant；否则 `HOSTING_TENANT_MISMATCH`；
  - 请求 `service_subject` 等于配置服务主体且不等于注册 caller；否则 `HOSTING_PLATFORM_SERVICE_SUBJECT_MISMATCH`。
- `reject_platform_service_subject` 基于配置与已持久化平台节点主体识别服务主体，覆盖节点注册、设备授权、群授权/许可/分配/租约/撤销/清理/内容准备/复制/导入/取件；返回 `HOSTING_PLATFORM_SERVICE_SUBJECT_FORBIDDEN`，误加为群成员也不得充当群操作者或复用 owner permit。
- `hosting_health`/`hosting_events` 默认改为 `HostingTenantScope::SelfHosted`，不泄露平台租户记录。
- 新增 `hosting_platform_health(caller, tenant_id)` / `hosting_platform_events(caller, tenant_id, limit)`，经 `authorize_platform_operator` 校验启用 + tenant 匹配 + caller=配置服务主体；错误码 `HOSTING_PLATFORM_DISABLED`、`HOSTING_TENANT_MISMATCH`、`HOSTING_PLATFORM_OPERATOR_UNAUTHORIZED`。
- 平台租户事件在追加时解析并记录 `service_subject` 审计主体；清理仍按 assignment/tenant/group 过滤。

### 3.3 store 合同

`crates/asend-store-sqlite/tests/hosting_contract.rs` 补跨租户 lease 保存拒绝断言；既有合同继续覆盖 grants/assignments/objects/replicas/events 的 tenant scope 与跨租户引用拒绝。

### 3.4 CLI 与桌面本地入口

- `crates/asend-cli/src/main.rs`：`open_app_with_platform`；所有既有命令默认 disabled。
- `crates/asend-cli/src/hosting_cli.rs`：`hosting-setup` 支持 `--platform-enable true --platform-tenant HEX --platform-data-location LABEL`（复用 `--service-domain/--service-peer` 作为平台服务主体），输出 `provider=... tenant=...`；不完整/非法参数退出 2。
- `crates/asend-desktop/src/{entry.rs,state.rs,server.rs}`：`serve` 支持同套显式 CLI 平台参数；默认 `open_app` 仍 disabled；`open_app_with_platform` 注入配置。无环境变量隐式开启。

### 3.5 测试与架构守卫

- 新增/扩展：
  - `crates/asend-core/tests/hosting_platform.rs`（3 项）
  - `crates/asend-desktop/tests/hosting_platform.rs`（1 项，真实 serve 进程）
  - `crates/asend-cli/tests/hosting_platform_cli.rs`（1 项，真实 CLI）
  - `crates/asend-core/tests/hosting_grants.rs` 夹具显式启用测试平台配置（原测试验证平台 tenant mismatch）。
  - `crates/asend-store-sqlite/tests/hosting_contract.rs` lease 跨租户拒绝。
  - `crates/asend-core/tests/architecture.rs` HOST-08 配置/方法/错误码/CLI/桌面入口守卫。

## 4. 验证结果

- `cargo fmt --all -- --check`：退出 **0**。
- `cargo test -p asend-core --test hosting_platform --locked --offline`：退出 **0**，**3 passed**（`evidence/HOST-08/core-platform.log`）：
  - 默认关闭 + 类型化 CLI 显式 opt-in + 环境/文件来源拒绝 + 参数校验；
  - 平台节点默认拒绝、错租户/错服务主体/复用 owner 拒绝、正确配置接受；
  - 独立服务主体即使为群成员也被拒绝所有 owner/许可动作；
  - 双租户 health/events 隔离、错租户/错主体/禁用拒绝、跨租户清理拒绝、A 清理不影响 B、事件 `service_subject` 审计、跨租户对象引用拒绝。
- `cargo test -p asend-desktop --test hosting_platform --locked --offline`：退出 **0**，**1 passed**（`evidence/HOST-08/desktop-platform.log`）：真实 serve 默认平台注册 403 `HOSTING_PLATFORM_DISABLED`；显式 CLI 参数启动后错租户/错服务主体 403，正确平台节点 200，`GET /api/v1/hosting` 无平台记录泄露。
- `cargo test -p asend-cli --test hosting_platform_cli --locked --offline`：退出 **0**，**1 passed**（`evidence/HOST-08/cli-platform.log`）：真实 CLI 平台 setup 成功且输出 provider/tenant；默认 status/events 不泄露平台记录；平台服务主体撤销被拒；缺 tenant 退出 2。
- store 合同：`hosting_contract` **3 passed**（`evidence/HOST-08/store-contract.log`）。
- 回归：
  - core：`hosting_grants` 1 passed、`hosting_migration` 2 passed、`hosting_capacity_health` 4 passed、`hosting_revocation` 4 passed、`hosting_content` 5 passed。
  - desktop：`hosting_grants` 1 passed、`hosting_health` 1 passed、`hosting_wizard` 1 passed。
  - CLI：`hosting_cli` 1 passed。
  - `architecture` **24 passed**。
- `cargo clippy --workspace --all-targets --locked --offline -- -D warnings`：退出 **0**（`evidence/HOST-08/clippy.log`）。
- `./scripts/ci-check.sh`：退出 **0**；**95 个测试结果合计 344 passed、0 failed**；`openspec validate --all --strict` **127 passed**（`evidence/HOST-08/ci-check.log`、`ci-check.exit`）。
- 前端行为回归：`v04_info.mjs` **41/41** 退出 **0**；`frontend_contract.mjs` 退出 **0**。
- `git diff --check`：退出 **0**。

## 5. 未测项（NOT_RUN）

- HOST-09+：平台运营 CLI/独立审计导出/远程控制契约/远程 wire 未实现；平台运营只读查询仅 core API，桌面/CLI 尚无平台运营状态/事件视图。
- 真实跨机平台节点、公网入口、独立平台进程部署、真实多租户部署/数据加密/运维访问审批演练均为 `NOT_RUN`；本轮验证仅同机/隔离数据目录本地受控入口。
- 平台清理仍只更新受控元数据，不物理删除 `hosting-objects` 字节，不验证/不声称删除用户本地或其他设备副本。
- 真实断电/满盘/弱网、Windows/macOS 真机、移动、Tauri/WebView、时钟回拨/休眠唤醒仍 `NOT_RUN`。

## 6. 回退方式

删除：

- `crates/asend-core/tests/hosting_platform.rs`
- `crates/asend-desktop/tests/hosting_platform.rs`
- `crates/asend-cli/tests/hosting_platform_cli.rs`
- `evidence/HOST-08/`、`evidence/HOST-08.md`

还原：

- `crates/asend-kernel/src/config.rs` 平台配置类型与解析
- `crates/asend-core/src/app/{mod.rs,hosting.rs}` 平台字段/builder、注册检查、服务主体拒绝、scoped health/events、事件 service_subject
- `crates/asend-cli/src/{main.rs,hosting_cli.rs}` 平台 opt-in 参数与输出
- `crates/asend-desktop/src/{entry.rs,state.rs,server.rs,prelude.rs}` 平台配置接线
- `crates/asend-core/tests/hosting_grants.rs` 夹具显式平台配置
- `crates/asend-store-sqlite/tests/hosting_contract.rs` lease 跨租户断言
- `crates/asend-core/tests/architecture.rs` HOST-08 守卫
- `openspec/changes/m1-hosting-grant/{tasks.md,implementation-plan.md}` 与 `WORK.md` 本轮记录

无既有 `messages.db`/`files.sqlite` schema 迁移；不触碰既有消息/文件库与 `evidence/UI-GUIDE-01/`。

## 7. 下一步

按计划执行 **HOST-09**：平台运营工具 + 远程控制契约（CLI/审计；远程 wire 未冻结前保持 `NOT_RUN`，不向 r2 帧或 loopback token 塞入平台控制能力）；不自动提交、不推送。
