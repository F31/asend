# HOST-17 托管清理的受控内容擦除

2026-12-26，任务 **HOST-17**（补齐 HOST-05/HOST-06 留下的受控 `hosting-objects` 字节物理擦除缺口；不改变用户本地/其他设备副本诚实边界）。基线 `ca4f7b8`；分支 `main`；保留原有未跟踪 `evidence/UI-GUIDE-01/` 不动。本轮有 kernel/core/desktop/CLI/UI/ADR/测试改动；未提交、未推送。

## 1. 目标与边界

1. **受控字节擦除**：`HostingContentStore` 新增 `erase_object`；本地 `FileHostingContentStore` 仅在严格 `storage_ref`（`objects/<32hex>.bin`）校验通过后真实 `remove_file` 删除 `hosting-objects` 下的受控字节；已不存在返回 `Ok(false)`，IO/非法引用返回错误。
2. **清理诚实/可重试**：`cleanup_hosting_assignment` 仅对已撤销/过期分配按原逻辑停止对象与标记副本 `Removed`，并在当前本地存储适配器合格时尝试擦除每条受控副本；返回值新增 `controlled_replicas_erased`（已删除或确认不存在的受控副本数，重放稳定）。任一擦除失败或当前注入存储不合格时，不调用不合格外部存储，`remaining_obligations` 保留 `CONTROLLED_STORAGE_ERASURE_NOT_EXECUTED`；同操作重试可继续擦除并清除该义务。
3. **保留用户副本诚实声明**：即使受控字节全部清除，清理仍返回 `complete=false`、`user_local_copies_removed=false` 与 `USER_LOCAL_COPIES_NOT_VERIFIED`；不删除/不声称删除发布者源文件、成员个人原件、已保存到 `files/output/` 的副本或其他设备副本。
4. **边界**：不选择/不调用不合格外部存储；不修改原生 r2 协议、不改既有 `messages.db`/`files.sqlite` schema、不新增表或外部 crate；真实断电/满盘/ENOSPC/EIO/跨机撤销传播/外部存储仍 `NOT_RUN`。

## 2. 红灯与实现

### 红灯

- 新增 `crates/asend-core/tests/hosting_cleanup_erasure.rs` 2 项：清理真实导入对象的受控字节并保留源文件/本地 SAVED 副本且重放幂等；真实 IO 失败保留义务并重试恢复。实现前运行 `cargo test -p asend-core --test hosting_cleanup_erasure --locked --offline` 退出 **101**（`HostingCleanupOutcome` 缺 `controlled_replicas_erased` 字段，`evidence/HOST-17/red-cleanup-erasure.log`）。

### 实现

- `crates/asend-kernel/src/hosting.rs`：`HostingContentStore` 新增 `erase_object(data_dir, storage_ref) -> Result<bool, HostingContentStoreError>` 文档契约。
- `crates/asend-core/src/hosting_content.rs`：`FileHostingContentStore::erase_object` 复用 `validate_storage_ref`，真实 `std::fs::remove_file`；`NotFound => Ok(false)`，其他错误 `Io`；能力声明注释更新。
- `crates/asend-core/src/app/hosting.rs`：
  - `HostingCleanupOutcome` 增加 `controlled_replicas_erased`；
  - 清理开始检查 `ensure_hosting_storage_adapter_eligible().is_ok()`；在每条副本循环内先擦除（合格时）或标记未完成（不合格时），再按原逻辑标记 `Removed`/事件；
  - `remaining_obligations` 基础保留 `USER_LOCAL_COPIES_NOT_VERIFIED`，仅当擦除未完成/未确认时追加 `CONTROLLED_STORAGE_ERASURE_NOT_EXECUTED`；保持 `complete=false`、`user_local_copies_removed=false`。
- `crates/asend-desktop/src/hosting_api.rs`：清理响应新增 `controlled_replicas_erased`。
- `crates/asend-cli/src/hosting_cli.rs`：`hosting-cleanup` 输出 `controlled_replicas_erased=` 与真实 obligations。
- `crates/asend-desktop/assets/app.js`：向导撤销/清理状态展示“确认清除 N 个受控内容副本”，保留 `complete=false`、`user_local_copies_removed=false` 与不声称删除用户本地副本的声明。
- `crates/asend-core/tests/hosting_storage_adapter.rs`：扩展不合格外部存储双测，确认清理不调用其擦除（`erases=0`）、保留义务且本地受控字节仍在。
- 新增 `docs/adr/ADR-010-hosting-cleanup-controlled-erasure.md`；更新 ADR-008 对本地擦除的说明；architecture 新增擦除守卫（28 项）。
- 测试/文档断言补充：`hosting_wizard` 断言真实 HTTP `controlled_replicas_erased=1`、obligations 不含未执行擦除且 `hosting-objects/objects/<id>.bin` 已消失；`hosting_cli` 同样断言输出。

## 3. 验证结果

- `cargo test -p asend-core --test hosting_cleanup_erasure --test hosting_storage_adapter --locked --offline`：退出 **0**，**3 passed**（`evidence/HOST-17/green-cleanup-erasure.log`）：
  - 清理删除真实导入对象的受控文件，`controlled_replicas_erased=1`、obligations 仅剩 `USER_LOCAL_COPIES_NOT_VERIFIED`、`complete=false`、`user_local_copies_removed=false`；发布者源文件与成员本地 SAVED 文件保持原字节；同操作重放计数/义务稳定且不新增事件；
  - 真实 `remove_file` 失败（用目录占位触发标准 IO 错误）返回 `controlled_replicas_erased=0` 且保留 `CONTROLLED_STORAGE_ERASURE_NOT_EXECUTED`；恢复文件后同操作重试擦除成功并清除该义务；
  - 不合格外部存储清理不调用外部擦除、保留义务且本地受控字节仍在。
- `cargo test -p asend-desktop --test hosting_wizard --locked --offline`：退出 **0**，**1 passed**（`evidence/HOST-17/desktop-wizard.log`），断言 HTTP 清理字段、真实文件删除与诚实义务。
- `cargo test -p asend-cli --test hosting_cli --locked --offline`：退出 **0**，**1 passed**（`evidence/HOST-17/cli-hosting.log`）。
- `cargo test -p asend-core --test architecture --locked --offline`：退出 **0**，**28 passed**（`evidence/HOST-17/architecture.log`）。
- `cargo build -p asend-desktop -p asend-cli --locked --offline`：退出 **0**（`evidence/HOST-17/build.log`）。
- `V07_OUT_DIR=evidence/HOST-17/live-v07 node crates/asend-desktop/tests/v07_live_hosting.mjs`：退出 **0**，**25/25 checks true**（`evidence/HOST-17/live-v07.log`，5 张新截图在 `evidence/HOST-17/live-v07/`；未覆盖 HOST-07 历史证据）。
- `node crates/asend-desktop/tests/frontend_contract.mjs`：退出 **0**（`evidence/HOST-17/frontend-contract.log`）。
- `cargo fmt --all -- --check`：退出 **0**（`evidence/HOST-17/fmt.log`）。
- `cargo clippy --workspace --all-targets --locked --offline -- -D warnings`：退出 **0**（`evidence/HOST-17/clippy.log`）。
- `./scripts/ci-check.sh`：退出 **0**（`evidence/HOST-17/ci-check.log`、`ci-check.exit`）；**107 个测试结果合计 375 passed、0 failed**；openspec **127 passed**。
- `openspec validate --all --strict --no-interactive`、`git diff --check`：退出 **0**（`evidence/HOST-17/openspec.log`、`diff-check.log`）。

## 4. 边界状态

- 本地受控存储清理已从“仅元数据标记”提升为真实受控字节擦除；`complete=false` 与 `USER_LOCAL_COPIES_NOT_VERIFIED` 仍准确，不冒充删除用户本地/其他设备副本。
- ADR-008 的外部存储严格撤销边界不变：不合格外部存储不选入、不读写、不调用擦除。
- 真实断电/崩溃窗口、真实满盘/ENOSPC/EIO/权限错误、跨机撤销传播、外部对象存储/CDN 实机与附件25 故障/容量演练仍 `NOT_RUN`；本次 IO 失败为受控目录占位触发的真实 `remove_file` 失败模型，不等同真实满盘/EIO。

## 5. 未测项（NOT_RUN）

- 真实断电/崩溃、满盘/ENOSPC/EIO/权限错误、弱网/跨机撤销传播、外部存储/CDN；
- 真实双机、Windows/macOS/移动/Tauri/独立实现、附件25 实机故障与万人容量演练；
- 远程平台控制面（`DRAFT_NOT_FROZEN`）与真实用户其他设备副本核实。

## 6. 回退方式

删除：

- `crates/asend-core/tests/hosting_cleanup_erasure.rs`
- `docs/adr/ADR-010-hosting-cleanup-controlled-erasure.md`
- `evidence/HOST-17/`、`evidence/HOST-17.md`

还原：

- `crates/asend-kernel/src/hosting.rs` 的 `erase_object` 端口与 `crates/asend-core/src/hosting_content.rs` 实现/注释
- `crates/asend-core/src/app/hosting.rs` 的 outcome 字段/擦除逻辑/义务条件
- `crates/asend-desktop/src/hosting_api.rs`、`crates/asend-cli/src/hosting_cli.rs`、`crates/asend-desktop/assets/app.js` 的字段与文案
- `crates/asend-core/tests/hosting_storage_adapter.rs` 的外部擦除计数/断言与 `hosting_wizard.rs`/`hosting_cli.rs` 断言
- ADR-008 说明、architecture 守卫、`tasks.md`/`implementation-plan.md` 与 `WORK.md` 本轮记录

不恢复已删除的受控字节，不删除任何用户文件，不修改既有数据库 schema；不触碰历史证据与 `evidence/UI-GUIDE-01/`。

## 7. 下一步

继续评估本地可验证残余；真实双机/断电/满盘/ENOSPC/EIO/弱网/跨机撤销传播/外部存储/容量演练与附件25、3.1 评审待环境；不自动提交、不推送。
