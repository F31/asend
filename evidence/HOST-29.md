# HOST-29 自托管 CLI `hosting-status` 公开对象/协传投影（HOST 2.3 / 可发现性收口）

2026-12-27，任务 **HOST-29**（补齐 CLI 自托管只读状态与桌面/平台视图的公开可发现性缺口：`hosting-status` 输出 workspace 公开对象/协传摘要，不泄漏正文、源路径、本地文件名、`storage_ref` 或操作 ID）。基线 `3140687`（工作区含 HOST-19～HOST-28 未提交改动）；本卡改动未提交、未推送。保留 `evidence/UI-GUIDE-01/` 与历史证据不动。

## 1. 发现的问题

- HOST-16 为桌面 `/api/v1/hosting` 增加自托管 `objects`/`contributions` 公开投影，HOST-20 为平台只读运营/导出 CLI 增加对象/协传公开摘要；
- 但自托管 `hosting-status` 只调用 `hosting_health()` 打印 item/grant，不输出现有对象与成员协传摘要；
- 成员/运营仅靠 `hosting-setup`/events 才能得知 ID，CLI 重启后无法列出已发布对象与协传状态（例如 STOPPED/EXPIRED），与桌面和平台视图不一致。

## 2. 红灯与实现

### 红灯

更新 `crates/asend-cli/tests/hosting_files101_cli.rs`：在真实 setup、源文件删除、本地保存、协传启用/上传/停止后运行 `hosting-status`：

- 期望输出 `objects=1`、`contributions=1`、`asend-hosting object object_id=<id> ... state=PUBLISHED ...`、`asend-hosting contribution contribution_id=<id> ... state=STOPPED ... uploaded_bytes=100 ...`；
- 期望包含公开 member 主体哈希，不含 `storage_ref`、源文件名 `cli-files101-source`、本地保存文件名 `saved-files101.bin`。
- 修复前退出 **101**：`hosting-status` 仅输出 health item/grant，无 `objects=`/`contributions=`/对象/协传行（`evidence/HOST-29/red-cli-workspace-status.log`）。
- 首次修复后测试因夹具只有一个操作者主体而误断言 `member_domain=21...`；实际该 CLI 测试中成员/操作者同一主体 `11...`，修正断言后通过，无产品放宽。

### 实现

- `crates/asend-cli/src/hosting_cli.rs` `run_status`：
  - 改从只读打开的自托管 `app.hosting_workspace()` 获取 health + objects + contributions；
  - 头部新增 `objects=`/`contributions=` 计数；
  - 逐条输出 `asend-hosting object` 公开字段（object/manifest/final_digest IDs、group/assignment ID、state、size、retention、replica_count、verified_at、revision）与 `asend-hosting contribution` 公开字段（contribution/object/assignment/group/node IDs、member 主体、state、max_bandwidth、expires、uploaded_bytes、revision）；
  - 输出不包含正文、源路径、本地文件名、`storage_ref`、operation ID；命令只读，不写数据库；
  - 不改 schema、协议、UI 或外部依赖。
- `crates/asend-core/tests/architecture.rs` CLI 守卫改为要求 `hosting_workspace` 与自托管 object/contribution 公开行（保持 29 项）。
- `docs/adr/ADR-009-hosting-files101-local-model.md` 补充 HOST-29 第 9 节。

## 3. 验证结果

- `cargo test -p asend-cli --test hosting_files101_cli --test hosting_cli --test hosting_platform_ops_cli --locked --offline`：退出 **0**，**3 passed**（`evidence/HOST-29/green-cli.log`）。
- `cargo test -p asend-core --test architecture --locked --offline`：退出 **0**，**29 passed**（`evidence/HOST-29/core-regression.log`）。
- `cargo fmt --all -- --check`：退出 **0**（`evidence/HOST-29/fmt.log`）。
- `cargo clippy --workspace --all-targets --locked --offline -- -D warnings`：退出 **0**（`evidence/HOST-29/clippy.log`）。
- `./scripts/ci-check.sh`：退出 **0**（`evidence/HOST-29/ci-check.log`、`ci-check.exit`）；**112 个测试结果合计 390 passed / 0 failed**；openspec **127 passed**、architecture **29 passed**、feature/依赖裁剪检查通过。
- `openspec validate --all --strict --no-interactive`、`git diff --check`：退出 **0**（`evidence/HOST-29/openspec.log`、`diff-check.log`）。

## 4. 边界状态与 NOT_RUN

- 本次仅补 CLI 本地只读投影与测试，非真实跨机/外部/容量演练；真实双机/异地网络取件、关机三天、成员协传网络分发/分片/多源/带宽调度、外部存储/CDN、附件 25 故障/容量实机演练、真实断电/满盘/弱网/睡眠恢复与平台远程控制面仍 **NOT_RUN**（远程控制面契约仍 `DRAFT_NOT_FROZEN`）。
- HOST 2.3 聚合任务保持未勾选：本地边界与可发现性继续收口，真实故障/容量/平台项仍待环境与证据。

## 5. 回退方式

还原：

- `crates/asend-cli/src/hosting_cli.rs` `run_status` 为仅 `hosting_health()` 输出（移除 object/contribution 行与计数）
- `crates/asend-cli/tests/hosting_files101_cli.rs` status 断言
- `crates/asend-core/tests/architecture.rs` CLI 守卫
- `docs/adr/ADR-009-hosting-files101-local-model.md` HOST-29 第 9 节
- `openspec/changes/m1-hosting-grant/tasks.md`、`implementation-plan.md` 与 `WORK.md` 本轮记录

删除：

- `evidence/HOST-29/`、`evidence/HOST-29.md`

不改数据库 schema，不删除历史记录/用户文件/已保存文件，不触碰 `evidence/UI-GUIDE-01/` 与既有 HOST-19～HOST-28 改动。
