# HOST-25 托管内容降级时即时失效成员协传（HOST 2.3 状态/失效边界）

2026-12-27，任务 **HOST-25**（补齐 HOST 2.3 状态诚实/失效边界：托管内容读取或摘要校验失败被降级时，关联的 Active 成员协传必须即时收敛为 EXPIRED，不能继续显示 ACTIVE 或等待下一次过期扫描）。基线 `3140687`（工作区含 HOST-19～HOST-24 未提交改动）；本卡改动未提交、未推送。保留 `evidence/UI-GUIDE-01/` 与历史证据不动。

## 1. 发现的问题

HOST-23 起，内容读取 IO 错误/内容缺失/摘要不符会把对象和副本持久化为 `Degraded`。但 `degrade_hosted_content` 只更新副本/对象并写事件，未处理该对象上仍为 `ACTIVE` 的成员协传：

- 协传记录继续为 `ACTIVE`，workspace/UI 仍显示正在供源并保留停用按钮；
- 新上传虽会被对象状态拒绝，但状态/事件与 HOST-18「对象非 Published 即失效」的扫描语义不一致；
- 若未触发 `expire_hosting_records` 扫描，该虚假 `ACTIVE` 可持续存在。

## 2. 红灯与实现

### 红灯

在 `crates/asend-core/tests/hosting_contribution_lifecycle.rs` 新增真实行为测试：

- `degrading_hosted_content_immediately_expires_active_member_contribution`：
  - 真实建链并启用成员协传、上传 64 字节；
  - 将受控 `hosting-objects/objects/<id>.bin` 替换为目录，调用真实取件触发 `HOSTING_CONTENT_READ_FAILED` 与对象降级；
  - 期望协传立即持久化为 `EXPIRED`、保留 `uploaded_bytes=64`、workspace 投影同步 `EXPIRED`、恰好一条 `CONTRIBUTION_EXPIRED` 事件；
  - 之后新上传返回 `HOSTING_CONTRIBUTION_EXPIRED`。
- 修复前退出 **101**：降级后协传仍为 `Active`（`evidence/HOST-25/red-contribution-degrade.log`）。

### 实现

- `crates/asend-core/src/app/hosting.rs`：
  - 新增 `expire_contributions_for_object(object_id, actor, now)`，仅对指定对象的 `Active` 协传调用既有 `expire_contribution_record(..., "contribution.expire", now)`（状态置 `Expired`、revision+1、保留上传字节、写脱敏 `CONTRIBUTION_EXPIRED` 事件）；
  - `degrade_hosted_content` 在对象降级与 `DEGRADED` 事件之后调用该收敛逻辑；
  - 不改变 HOST-18 到期扫描/分配撤销/清理级联语义，不改数据库 schema、协议、CLI/UI 或外部依赖。
- `docs/adr/ADR-009-hosting-files101-local-model.md` 补充 HOST-25 第 8 节。

## 3. 验证结果

- `cargo test -p asend-core --test hosting_contribution_lifecycle --locked --offline`：退出 **0**，**3 passed**（`evidence/HOST-25/green-contribution-lifecycle.log`）。
- 定向回归：`hosting_contribution_lifecycle`（3）、`hosting_contribution_bounds`（1）、`hosting_content`（6）、`hosting_files101`（4）、`hosting_cleanup_erasure`（2）全部通过（`evidence/HOST-25/core-regression.log`）。
- `cargo fmt --all -- --check`：退出 **0**（`evidence/HOST-25/fmt.log`）。
- `cargo clippy --workspace --all-targets --locked --offline -- -D warnings`：退出 **0**（`evidence/HOST-25/clippy.log`）。
- `./scripts/ci-check.sh`：首次因宿主文件系统 `ld terminated with signal 7 [Bus error]` 链接失败（环境错误，保留 `evidence/HOST-25/ci-check-env-link-bus-attempt1.log`，不记产品失败）；重试退出 **0**（`evidence/HOST-25/ci-check.log`、`ci-check.exit`）；**112 个测试结果合计 387 passed / 0 failed**；openspec **127 passed**、architecture **29 passed**、feature/依赖裁剪检查通过。
- `openspec validate --all --strict --no-interactive`、`git diff --check`：退出 **0**（`evidence/HOST-25/openspec.log`、`diff-check.log`）。

## 4. 边界状态与 NOT_RUN

- 本次用目录占位触发真实本地 read IO 降级模型，非真实 ACL/ENOSPC/EIO/断电/介质损坏演练；真实跨机/异地网络取件、关机三天、成员协传网络分发/分片/多源/带宽调度、外部存储/CDN、附件 25 故障/容量实机演练、真实断电/满盘/弱网/睡眠恢复与平台远程控制面仍 **NOT_RUN**（远程控制面契约仍 `DRAFT_NOT_FROZEN`）。
- HOST 2.3 聚合任务保持未勾选：本地状态/失效边界继续收口，真实故障/容量/平台项仍待环境与证据。

## 5. 回退方式

还原：

- `crates/asend-core/src/app/hosting.rs` `degrade_hosted_content` 的 `expire_contributions_for_object` 调用与新增 helper
- `crates/asend-core/tests/hosting_contribution_lifecycle.rs` 新增测试、导入
- `docs/adr/ADR-009-hosting-files101-local-model.md` HOST-25 说明
- `openspec/changes/m1-hosting-grant/tasks.md`、`implementation-plan.md` 与 `WORK.md` 本轮记录

删除：

- `evidence/HOST-25/`、`evidence/HOST-25.md`

不改数据库 schema，不删除历史记录/用户文件/已有协传记录，不触碰 `evidence/UI-GUIDE-01/` 与既有 HOST-19～HOST-24 改动。
