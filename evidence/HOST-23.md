# HOST-23 托管内容读取 IO 失败降级与真实恢复（HOST 2.3 假健康/权限失败边界）

2026-12-27，任务 **HOST-23**（补齐 HOST 2.3 假健康/读取权限失败边界：托管字节真实读取返回 IO 错误时，不得继续把对象/副本显示为已校验健康；必须降级并可在真实重新复制/发布后恢复）。基线 `3140687`（工作区含 HOST-19～HOST-22 未提交改动）；本卡改动未提交、未推送。保留 `evidence/UI-GUIDE-01/` 与历史证据不动。

## 1. 发现的问题

`retrieve_hosting_object` 与 `publish_hosting_object` 调用的内容校验中：

- 读取受控托管字节返回 `NotFound`/非法引用或摘要不符时，会把副本与对象降级为 `Degraded`；
- 但读取返回 `HostingContentStoreError::Io`（例如目标路径变成目录、权限/IO 故障）时，仅返回 `HOSTING_CONTENT_READ_FAILED`，**不降级** object/replica。

结果：实际读取已失败，但 `hosted_objects` 仍为 `Published`、`hosted_replicas` 仍为 `Verified`，健康投影的 `replica_verification` 仍显示 `Healthy`/`HOSTING_REPLICAS_VERIFIED`，构成“假健康”；UI/其他投影也可能继续显示可取件/可保存。

## 2. 红灯与实现

### 红灯

在 `crates/asend-core/tests/hosting_content.rs` 新增真实行为测试：

- `content_read_io_failure_degrades_health_and_recovers_through_verified_copy`：
  - 真实准备/复制/发布托管对象，确认健康检查 `replica_verification` 为 `Healthy`；
  - 将受控 `hosting-objects/objects/<id>.bin` 替换为目录，触发真实 `std::fs::read` IO 错误（非 `NotFound`）；
  - 期望取件返回 `HOSTING_CONTENT_READ_FAILED`，同时对象与副本真实持久化为 `Degraded`（`verified_at_ms=None`），审计事件含 `READ_FAILED` 与 `DEGRADED`，健康投影 `replica_verification` 变为 `Degraded`/`HOSTING_REPLICA_UNVERIFIED`；
  - 移除目录后通过真实 `copy_hosting_object_replica` + `publish_hosting_object` 重新校验并恢复为 `Hosted`→`Published`，取件成功且健康检查恢复 `Healthy`。
- 修复前退出 **101**：读取失败后对象仍为 `Published`（`evidence/HOST-23/red-content-read-failure.log`）。

### 实现

- `crates/asend-core/src/app/hosting.rs`：
  - `retrieve_hosting_object` 与 `verify_hosted_content` 在 `HostingContentStoreError::Io` 分支调用既有 `degrade_hosted_content(..., "READ_FAILED")`，再返回原有 `HOSTING_CONTENT_READ_FAILED`；
  - 降级沿既有路径更新 replica 为 `Degraded`/清除 `verified_at_ms`、object 为 `Degraded`、写 `ReplicaRecorded(READ_FAILED)` 与 `ObjectUpdated(DEGRADED)` 脱敏事件；
  - 不删除任何字节或用户文件，不改变 `NotFound`/摘要不符原有降级语义，不修改数据库 schema、协议、CLI/UI 或外部依赖。

## 3. 验证结果

- `cargo test -p asend-core --test hosting_content --locked --offline`：退出 **0**，**6 passed**（`evidence/HOST-23/green-content.log`）。
- 定向回归：`hosting_content`（6）、`hosting_files101`（4）、`hosting_capacity_health`、`hosting_storage_adapter`（1）、`hosting_revocation_recovery`（2）全部通过（`evidence/HOST-23/core-regression.log`）。
- `cargo fmt --all -- --check`：退出 **0**（`evidence/HOST-23/fmt.log`）。
- `cargo clippy --workspace --all-targets --locked --offline -- -D warnings`：首次运行因宿主文件系统写 `target/debug/incremental/.../dep-graph.part.bin` 返回 `Input/output error (os error 5)` 失败（环境错误，保留日志 `evidence/HOST-23/clippy-env-eio-attempt1.log`，不记产品失败）；重试退出 **0**（`evidence/HOST-23/clippy.log`）。
- `./scripts/ci-check.sh`：退出 **0**（`evidence/HOST-23/ci-check.log`、`ci-check.exit`）；**111 个测试结果合计 385 passed / 0 failed**；openspec **127 passed**、architecture **29 passed**、feature/依赖裁剪检查通过。
- `openspec validate --all --strict --no-interactive`、`git diff --check`：退出 **0**（`evidence/HOST-23/openspec.log`、`diff-check.log`）。

## 4. 边界状态与 NOT_RUN

- 本次用目录占位触发真实本地 `read` IO 错误，并非真实权限 ACL/ENOSPC/EIO/断电或介质损坏演练；真实外部存储/CDN 仍不参与。
- 真实跨机/异地网络取件、关机三天、成员协传网络分发/分片/多源/带宽调度、附件 25 故障/容量实机演练、真实断电/满盘/弱网/睡眠恢复与平台远程控制面仍 **NOT_RUN**（远程控制面契约仍 `DRAFT_NOT_FROZEN`）。
- HOST 2.3 聚合任务保持未勾选：本地假健康/失败恢复边界继续收口，真实故障/容量/平台项仍待环境与证据。

## 5. 回退方式

还原：

- `crates/asend-core/src/app/hosting.rs` `retrieve_hosting_object` 与 `verify_hosted_content` 的 `HostingContentStoreError::Io` 分支（移除 `degrade_hosted_content(..., "READ_FAILED")` 调用）
- `crates/asend-core/tests/hosting_content.rs` 新增测试函数与 `HostingTenantScope` 导入
- `openspec/changes/m1-hosting-grant/tasks.md`、`implementation-plan.md` 与 `WORK.md` 本轮记录

删除：

- `evidence/HOST-23/`、`evidence/HOST-23.md`

不改数据库 schema，不删除历史记录/用户文件/已有托管字节，不触碰 `evidence/UI-GUIDE-01/` 与既有 HOST-19～HOST-22 改动。
