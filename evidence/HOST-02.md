# HOST-02 设备允许、群委派与运行许可双层授权闭环

2026-12-26，任务 **HOST-02**（按 `openspec/changes/m1-hosting-grant/implementation-plan.md` 顺序；承接 HOST-01）。基线 `ca4f7b8`；分支 `main`；保留原有未跟踪 `evidence/UI-GUIDE-01/` 不动。本轮有核心应用服务/桌面受控入口/测试/架构守卫改动；未提交、未推送。

## 1. 目标与边界

实现设备所有者许可 `device_allow`、群管理侧委派 `group_delegation` 与运行许可 `runtime_permit` 的双层授权交集和每次动作复核；拒绝缺层、空交集、过期、撤销、revision/generation 失效、错群、错租户、非授权群操作者；提供核心 `AppService` 幂等与桌面严格 HTTP 受控入口。未实现 HOST-03+ 的租约迁移、配额/健康投影、撤销清理 API、内容复制/取件、桌面向导 UI、平台运营/远程控制面；CLI hosting 子命令留 HOST-07。

## 2. 红灯（先写失败测试）

1. 新增 `crates/asend-core/tests/hosting_grants.rs`：真实 DataDir + `hosting.sqlite` + `AppService`，覆盖节点注册、设备/群委派、许可交集、过期/撤销/版本/代次/租户/非授权群操作者/错群/空交集/动作核权/幂等；实现前 `cargo test -p asend-core --test hosting_grants` 退出 **101**（缺 `HostingDeviceGrantRequest` 等与方法/构造参数），日志 `evidence/HOST-02/red-core-grants.log`。
2. 新增 `crates/asend-desktop/tests/hosting_grants.rs`：真实 `asend-desktop serve` + 真实群存储 + token/Origin HTTP 受控入口；实现前退出 **101**（POST 路由 405 METHOD_NOT_ALLOWED），日志 `evidence/HOST-02/red-desktop-grants.log`。

## 3. 实现内容

- **领域补充**：为运行许可同时关联群委派与设备允许父许可，`HostingGrant` 增加 `device_parent_grant_id: Option<[u8; 16]>`；`RuntimePermit` 要求 `parent_grant_id`（群委派）与 `device_parent_grant_id`（设备允许）均存在且不同，其他授权类型两者均不得存在；`hosting.sqlite` `hosting_grants` 增加对应列/读写/不可变校验，HOST-01 合同测试同步更新（无既有数据迁移）。
- **核心应用服务**（`crates/asend-core/src/app/hosting.rs`、`app/mod.rs`）：
  - 新增请求 `HostingNodeRegisterRequest`、`HostingDeviceGrantRequest`、`HostingGroupGrantRequest`、`HostingPermitRequest`。
  - `AppService` 注入 `Arc<dyn HostingRepository>`（依赖倒置）；桌面/CLI 组合根打开独立 `hosting.sqlite`；移动端只读入口显式使用 `UnavailableHostingRepository`，不因缺少托管库破坏已有数据目录；`AppService::open/with_ports/open_local/with_local_ports` 注入新增端口。
  - `register_hosting_node`：校验调用者/操作 ID/领域；确定性 node_id（operation_id + blake3），同操作幂等重放、同操作异参 `OPERATION_CONFLICT`，领域校验 provider/tenant/能力/实例代次。
  - `create_hosting_device_grant` / `create_hosting_group_grant`：校验未来过期、节点可用；设备许可继承节点 tenant 与当前 instance_generation；群委派要求 `group_load` 存在且调用者是未撤销真实群成员（MVP 不宣称完整群主/管理员角色或多人审批）；确定性 grant_id 与幂等重放/冲突。
  - `issue_hosting_permit`：要求调用者为活跃群成员且为该群委派 issuer；核对设备许可/群委派类型、节点/群/issuer 关联、租户一致；过期/撤销/Expired 状态拒绝；校验期望 device/group revision（`HOSTING_VERSION_CONFLICT`）与 device/instance generation（`HOSTING_GENERATION_STALE`）；计算动作交集（空则 `HOSTING_SCOPE_EMPTY`）与限额/带宽/保留期/到期时间取交集；保存 `RuntimePermit` 并关联双父许可，幂等重放/冲突。
  - `authorize_hosting_action`：每次动作重核 permit 状态/过期/动作范围/节点可用与实例代次/父设备许可与父群委派状态、过期、租户、关联和动作仍同时允许；任何失败明确错误码。
  - 错误映射：`INVALID_HOSTING_REQUEST`、`HOSTING_NOT_AUTHORIZED`、`HOSTING_GROUP_NOT_FOUND`、`HOSTING_NODE_NOT_FOUND`、`HOSTING_GRANT_NOT_FOUND`、`HOSTING_NODE_REVOKED`、`HOSTING_GRANT_REVOKED`、`HOSTING_GRANT_EXPIRED`、`HOSTING_SCOPE_EMPTY`、`HOSTING_VERSION_CONFLICT`、`HOSTING_GENERATION_STALE`、`HOSTING_TENANT_MISMATCH`、`OPERATION_CONFLICT` 等。
- **桌面受控 HTTP 入口**（`crates/asend-desktop/src/{config.rs,requests.rs,hosting_api.rs,routes.rs,state.rs,main.rs}`）：
  - 新增严格 `deny_unknown_fields` 解析：节点注册、设备许可、群委派、运行许可、动作核权；所有 POST 均令牌 + 同源 Origin + 数据目录写权限复核；无令牌 401、无 Origin/错源 403、未知字段/零 ID/非法 provider/空动作 400。
  - 新增路由：`POST /api/v1/hosting/nodes`、`/grants/device`、`/grants/group`、`/permits`、`/authorize`；响应只含公开 ID/状态/限额/revision/代次，不记录密钥/正文。
  - `GET /api/v1/hosting` 旧缺条件投影与前端群管理禁用入口暂保持不变（HOST-04 健康投影/HOST-07 UI 向导再启用）。
- **测试/架构守卫**：
  - 核心 `hosting_grants.rs` 1 项综合真实闭环（见验证结果）。
  - 桌面 `hosting_grants.rs` 1 项真实 HTTP/真实 serve 闭环（见验证结果）。
  - `architecture.rs` 新增 `hosting_application_service_and_desktop_adapter_keep_authorization_centralized`，断言核心应用集中授权、桌面适配只调用 `state.app` 且不含 SQLite/SQL，路由与解析器存在；架构测试 24 项。

## 4. 验证结果

- `cargo fmt --all -- --check`：退出 **0**。
- `cargo test -p asend-core --test hosting_grants --locked --offline`：退出 **0**，**1 passed**（`evidence/HOST-02/core-grants.log`）：真实 DataDir/hosting.sqlite/AppService；节点注册幂等与冲突；设备许可/群委派幂等与冲突；非成员/未知群/已撤销成员群委派拒绝；缺设备许可/错类型/旧 revision/旧 generation/非成员许可/错群/空交集/跨租户均明确拒绝；许可限额/带宽/保留/到期取交集并关联双父；动作核权通过/越权拒绝；时钟推进后过期拒绝；父设备许可撤销后旧许可拒绝；节点实例代次升级后旧 expected generation 拒绝。
- `cargo test -p asend-desktop --test hosting_grants --locked --offline`：退出 **0**，**1 passed**（`evidence/HOST-02/desktop-grants.log`）：真实 `asend-desktop serve` + 真实群存储；401/403/未知字段 400；节点/设备许可/群委派/运行许可/动作核权 200；幂等重放同 ID；同操作异参 409 OPERATION_CONFLICT；非成员 403 HOSTING_NOT_AUTHORIZED；旧 revision 409 HOSTING_VERSION_CONFLICT；越权动作 403；核权无令牌 401/无 Origin 403。
- HOST-01 回归：`hosting_domain` **4 passed**、`hosting_contract` **3 passed**（`evidence/HOST-02/regression-*.log`）。
- `architecture`：**24 passed**（`evidence/HOST-02/architecture.log`）。
- `cargo clippy --workspace --all-targets --locked --offline -- -D warnings`：退出 **0**（`evidence/HOST-02/clippy.log`）。
- `./scripts/ci-check.sh`：退出 **0**；**85 个测试结果合计 321 passed、0 failed**；`openspec validate --all --strict` **127 passed**（`evidence/HOST-02/ci-check.log`、`ci-check.exit`）。
- `git diff --check`：退出 **0**。

## 5. 未测项（NOT_RUN）

- HOST-03+：租约/单写迁移/接管隔离、配额容量/健康投影、撤销/过期清理 API、托管内容副本/发布/取件、桌面向导/CLI hosting 命令、个人偏好与状态显示、平台租户运营/SLA/审计、远程平台控制面均未实现。
- `GET /api/v1/hosting` 仍为旧缺条件静态投影；前端群管理“群组托管”仍禁用；未接入浏览器 UI 验收。
- 群委派 MVP 仅校验真实群存在 + 调用者为未撤销群成员，尚未建模群主/管理员角色、多人审批/治理签名；不宣称多人治理已实现。
- 真实双机/断电/弱网/Windows/macOS/移动真机/Tauri 仍 `NOT_RUN`。
- 本轮未做真实多租户平台运营部署；跨租户由领域/存储校验与核心测试覆盖，平台运营隔离/审计未实现。

## 6. 回退方式

删除 `crates/asend-core/src/app/hosting.rs`、`crates/asend-core/tests/hosting_grants.rs`、`crates/asend-desktop/src/hosting_api.rs`、`crates/asend-desktop/tests/hosting_grants.rs`、`evidence/HOST-02/`、`evidence/HOST-02.md`；还原 `crates/asend-core/src/app/mod.rs`、`crates/asend-core/tests/{app_service.rs,architecture.rs}`、`crates/asend-kernel/src/{hosting.rs}` 的 `device_parent_grant_id` 增补、`crates/asend-store-sqlite/src/hosting_manager.rs` 与 `tests/hosting_contract.rs`、`crates/asend-desktop/src/{main.rs,config.rs,requests.rs,routes.rs,state.rs,server.rs,entry.rs,prelude.rs}`、`crates/asend-cli/src/{main.rs,file_cli.rs}`、`crates/asend-mobile/src/lib.rs`、`openspec/changes/m1-hosting-grant/{tasks.md,implementation-plan.md}` 与 `WORK.md` 本轮记录。无既有数据迁移；如已创建 `hosting.sqlite` 可直接删除；不改既有消息/文件库，不触碰既有证据/`evidence/UI-GUIDE-01/`。

## 7. 下一步

按计划执行 **HOST-03**：先写失败测试，实现托管分配、持久化租约、单写代次、冻结/校验/激活/对账与禁止未隔离强制接管的迁移状态机；不实现 HOST-04+ 配额/健康/撤销清理/内容/UI/平台运营。本轮单卡停止，不自动提交、不推送。
