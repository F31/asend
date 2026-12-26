# HOST-06 最小托管内容副本、发布与本地托管取件

2026-12-26，任务 **HOST-06**（按 `openspec/changes/m1-hosting-grant/implementation-plan.md` 顺序；承接 HOST-05）。基线 `ca4f7b8`；分支 `main`；保留原有未跟踪 `evidence/UI-GUIDE-01/` 不动。本轮有 kernel/core/测试/架构守卫改动；未提交、未推送。

## 1. 目标与边界

实现最小托管内容生命周期：

1. `PREPARING`：登记不可变 manifest、final digest、大小、群/分配/租户、保留期；需有效写租约/代次、活跃群成员、容量/配额与保留期校验。
2. `HOSTED`：从本地来源文件复制字节，由应用复算摘要并验证大小；原子写入托管内容存储，登记 `VERIFIED` 副本，对象转 `HOSTED`。
3. `PUBLISHED`：仅已 `HOSTED` 且有已验证副本的对象可发布；发布前重新读取托管字节复算摘要。
4. 本地托管取件：来源文件删除后仍从托管字节读取并复算摘要；撤销/过期/未发布/未校验副本/摘要不符均显式拒绝；取件不声称会员端 `SAVED`，返回 `member_saved=false` 与 `saved_barrier=FILE_COMMIT_BARRIER_REQUIRED`。
5. 摘要不符/内容缺失时把副本与对象标为 `DEGRADED` 并记录固定结果码事件，健康投影不再显示健康。

未实现 HOST-07+ CLI/桌面 UI 向导、平台运营/真实部署/远程控制面；取件是本地同进程文件存储读取，不是跨机/网络取件；清理仍未物理删除托管字节。

## 2. 红灯（先写失败测试）

新增 `crates/asend-core/tests/hosting_content.rs`，真实 `DataDir`/`hosting.sqlite`/`AppService` 与本地文件字节全链路 4 项行为测试。实现前运行 `cargo test -p asend-core --test hosting_content --locked --offline` 退出 **101**，缺 `HostingObjectPrepareRequest`/`HostingObjectCopyRequest`/`HostingObjectPublishRequest`/`HostingObjectRetrieveRequest`/`HostingObjectCopyOutcome`、`HOSTING_CONTENT_DIR` 与对象方法，日志 `evidence/HOST-06/red-core-content.log`。

## 3. 实现内容

- **kernel 内容存储端口**（`crates/asend-kernel/src/hosting.rs`、`config.rs`）：
  - 新增 `HostingContentStore` 与 `HostingContentStoreError::{NotFound,InvalidRef,Io}`：仅安全存取字节，不做数据库/网络 I/O；
  - 配置常量 `HOSTING_MAX_OBJECT_BYTES = 64 MiB`、`HOSTING_CONTENT_DIR = "hosting-objects"`。
- **文件内容存储适配器**（`crates/asend-core/src/hosting_content.rs`）：
  - `FileHostingContentStore::write_object`：创建 `hosting-objects/objects`，经 `crate::persist::atomic_write` 原子写入 `<32hex>.bin`（唯一临时文件 + `sync_all` + rename）；
  - `read_object`：严格只接受 `objects/<32hex>.bin`，拒绝路径穿越/非法引用；缺失返回 `NotFound`。
- **应用服务对象生命周期**（`crates/asend-core/src/app/hosting.rs`）：
  - 新增 `HostingObjectPrepareRequest`、`HostingObjectCopyRequest`、`HostingObjectCopyOutcome`、`HostingObjectPublishRequest`、`HostingObjectRetrieveRequest`、`HostingRetrieveOutcome` 并在 `app/mod.rs` 导出。
  - `AppService` 注入 `hosting_content: Arc<dyn HostingContentStore>`，默认 `FileHostingContentStore`，提供 `with_hosting_content_store`。
  - `prepare_hosting_object`：校验 caller/群成员/写租约与代次、容量/配额、manifest/digest 非零、大小 ≤ 64 MiB、保留期 >0 且不超过 assignment `retention_until_ms`；登记 `PREPARING` 对象并记录 `ObjectCreated/PREPARING`；同操作幂等，异参 `OPERATION_CONFLICT`。
  - `copy_hosting_object_replica`：要求有效写授权且对象未撤销/过期；本地来源文件不存在/非普通文件返回 `HOSTING_SOURCE_UNAVAILABLE`；超限返回 `HOSTING_OBJECT_TOO_LARGE`；读取字节后复算 `compute_final_digest(manifest_id, [blake3(bytes)])`，大小或摘要不符返回 `HOSTING_DIGEST_MISMATCH` 且不保存副本、对象保持 `PREPARING`；容量准入后原子写入托管存储，保存/升级 `VERIFIED` 副本并记录 `ReplicaRecorded/VERIFIED`，对象转 `HOSTED` 并记录 `ObjectUpdated/HOSTED`；支持幂等重放与“副本已验证但对象尚未转 HOSTED”的部分恢复。
  - `publish_hosting_object`：仅 `Hosted` 对象可发布；必须有已验证副本且重读托管字节复算摘要；缺失/摘要不符时降级并拒绝；成功后转 `PUBLISHED` 并记录 `ObjectUpdated/PUBLISHED`；已发布对象同调用幂等返回。
  - `retrieve_hosting_object`：校验群活跃成员、assignment 必须 `Active`、三层授权链仍有效、对象未到期且 `Published`、存在已验证副本；仅从托管字节存储读取并复算摘要；成功返回 `bytes`、`final_digest`、`content_verified=true`、`delivered_bytes`、`member_saved=false`、`saved_barrier="FILE_COMMIT_BARRIER_REQUIRED"`；摘要不符/字节缺失时把副本与对象标为 `Degraded`，记录 `DIGEST_MISMATCH`/`MISSING` 与 `DEGRADED` 事件并返回 `HOSTING_CONTENT_DIGEST_MISMATCH`/`HOSTING_CONTENT_MISSING`；后续检索返回 `HOSTING_OBJECT_DEGRADED`。
  - 事件仍只含固定结果码、公开 ID/修订/租户/时间，不含路径或字节。
- **架构守卫**：`architecture.rs` 增加 HOST-06 方法、错误码、`FILE_COMMIT_BARRIER_REQUIRED`、`HostingContentStore` 与 `FileHostingContentStore` 原子写/无 SQLite 守卫。

## 4. 验证结果

- `cargo fmt --all -- --check`：退出 **0**。
- `cargo test -p asend-core --test hosting_content --locked --offline`：退出 **0**，**4 passed**（`evidence/HOST-06/core-content.log`）：
  - 完整 `PREPARING→HOSTED→PUBLISHED`、幂等/同操作冲突、源文件删除后本地托管取件、`member_saved=false`/`saved_barrier`、无 `SAVED` 事件、健康副本校验 healthy；
  - 来源摘要不符拒绝且不登记副本、恢复源后成功、篡改托管字节检索 `HOSTING_CONTENT_DIGEST_MISMATCH` 并降级不健康、再次检索 `HOSTING_OBJECT_DEGRADED`；
  - 对象保留过期 `HOSTING_OBJECT_EXPIRED`、分配撤销 `HOSTING_ASSIGNMENT_REVOKED` 拒绝；
  - 来源不可达、保留期超限、零 manifest、超限大小显式拒绝。
- HOST-02～05 回归：
  - `hosting_grants`（core）1 passed、`hosting_migration` 2 passed、`hosting_capacity_health` 4 passed、`hosting_revocation` 4 passed；
  - `hosting_health`（desktop）1 passed。
- `cargo test -p asend-core --test architecture --locked --offline`：退出 **0**，**24 passed**（`evidence/HOST-06/architecture.log`）。
- `cargo clippy --workspace --all-targets --locked --offline -- -D warnings`：退出 **0**（`evidence/HOST-06/clippy.log`）。
- `./scripts/ci-check.sh`：退出 **0**；**90 个测试结果合计 336 passed、0 failed**；`openspec validate --all --strict` **127 passed**（`evidence/HOST-06/ci-check.log`、`ci-check.exit`）。
- `git diff --check`：退出 **0**。

## 5. 未测项（NOT_RUN）

- HOST-07+：CLI/桌面 UI 向导、平台租户运营/真实部署/远程控制面均未实现；无对象生命周期 HTTP/CLI 入口。
- 取件仅本地同进程文件存储读取，未实现跨机/网络源离线取件、跨设备分发、断点续传/流式大文件；当前整块读入内存且限制 ≤64 MiB。
- 未接入真实 r2 文件传输/提交屏障；`retrieve_hosting_object` 仅明确返回 `member_saved=false` 与 `saved_barrier=FILE_COMMIT_BARRIER_REQUIRED`，不生成 SAVED 证据。
- 清理仍未物理删除 `hosting-objects` 字节；HOST-05 的 `CONTROLLED_STORAGE_ERASURE_NOT_EXECUTED` 义务保持准确。
- 真实断电/满盘/弱网、Windows/macOS 真机、移动、Tauri/WebView、时钟回拨/休眠唤醒仍 `NOT_RUN`；文件存储原子替换仅经 Linux 本机测试。

## 6. 回退方式

删除：
- `crates/asend-core/src/hosting_content.rs`
- `crates/asend-core/tests/hosting_content.rs`
- `evidence/HOST-06/`、`evidence/HOST-06.md`

还原：
- `crates/asend-kernel/src/{config.rs,hosting.rs}` HOST-06 常量/内容端口
- `crates/asend-core/src/{lib.rs,app/mod.rs,app/hosting.rs}` HOST-06 内容存储/对象方法
- `crates/asend-core/tests/architecture.rs` 守卫
- `openspec/changes/m1-hosting-grant/{tasks.md,implementation-plan.md}` 与 `WORK.md` 本轮记录

无既有 `messages.db`/`files.sqlite` schema 迁移；不触碰既有消息/文件库与 `evidence/UI-GUIDE-01/`。

## 7. 下一步

按计划执行 **HOST-07**：先写失败测试，实现自托管 CLI/桌面 UI 向导（选项/预览/确认/撤销/错误/重试，真实服务与无假入口）；不实现 HOST-08+ 平台运营/远程控制面。本轮单卡停止，不自动提交、不推送。
