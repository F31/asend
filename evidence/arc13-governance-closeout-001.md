# arc13-governance-closeout-001

2026-12-25，仓库 HEAD `d597267`，工作目录 `/mnt/e/projects/asend`，任务：ARC-13 架构守护、基线与收尾清理。工具链 rustc/cargo 1.96.0、OpenSpec 1.3.1、Linux x86_64 容器（root，离线 `--locked --offline`）。

## 先写失败测试与首次失败

在实现前先向 `crates/asend-core/tests/architecture.rs` 追加 3 项 ARC-13 守卫并运行，初跑 **2 failed / 19 passed**（退出 101）：

- `ci_rules_baseline_and_architecture_docs_are_checked_in`：失败原因 `missing workspace file scripts/ci-check.sh`（尚无 CI 脚本、基线脚本、workflow、架构文档与 ADR-005）。
- `dead_code_and_legacy_wrappers_are_removed_from_sources`：失败原因 `crates/asend-bench/src/main.rs still contains dead/legacy marker "M0.1 scaffold"`（同时 `crates/asend-core/src/app/groups.rs` 保留 `#[allow(dead_code)] fn _unused(...)` 死函数）。
- `independent_profile_dependency_trees_trim_components`：初跑通过；新增为真实 `cargo tree` 依赖图守护，后续与 CI 脚本共同防止 feature 裁剪回归。

另新增 `crates/asend-store-sqlite/tests/baseline_pagination.rs` 作为可重复分页内存基线；初版本测试夹具使用了固定 conversation_id 导致 `ConversationConflict`，修正测试夹具为使用 `create_direct_conversation` 返回的 conversation_id 后通过（属测试夹具错误，不是产品缺陷）。

实现后架构 21 项全部通过，CI 脚本与基线脚本均退出 0。

## 实现变更

### 13.1 自动化架构检查与 CI 规则

- 新增 `scripts/ci-check.sh`（可执行）：固定打印 rustc/cargo 版本，执行
  - `cargo fmt --all -- --check`
  - `cargo check --workspace --all-targets --locked --offline`
  - `cargo clippy --workspace --all-targets --locked --offline -- -D warnings`
  - `cargo test -p asend-core --test architecture --locked --offline`
  - 六个独立 feature 检查：`asend-cli` minimal/messaging/transfer/headless、`asend-desktop` desktop、`asend-mobile` mobile（`--no-default-features --features ... --locked --offline`）
  - `cargo tree` 真实依赖树验证：minimal 不含 tokio/tokio-rustls/rustls/rcgen/x509-parser/sha2/time/rusqlite/asend-store-sqlite；mobile 不含 tokio/TLS/rcgen/x509/sha2/time 且保留 rusqlite
  - `cargo test --workspace --locked --offline --no-fail-fast`
  - `openspec validate --all --strict`（CLI 不存在时显式输出 NOT_RUN，不伪造通过）
- 新增 `.github/workflows/ci.yml`：ubuntu runner，安装 rust 1.96.0，记录 `rustc --version`/`cargo --version`，调用 `scripts/ci-check.sh` 与 `scripts/baseline.sh`。
- `crates/asend-core/tests/architecture.rs` 扩展至 21 项：
  - 新增 `independent_profile_dependency_trees_trim_components`：使用真实 `cargo tree --no-default-features --features ... --edges normal --prefix none` 校验 minimal/mobile/messaging/desktop 的必需/禁止依赖。
  - 新增 `ci_rules_baseline_and_architecture_docs_are_checked_in`：校验 ci/baseline 脚本关键命令、CI workflow、`docs/architecture.md` 与 `docs/adr/ADR-005-architecture-governance.md`。
  - 新增 `dead_code_and_legacy_wrappers_are_removed_from_sources`：扫描全部 `crates/*/src`，禁止 `_unused(`、`#[allow(dead_code)]`、`dispatch_fixed_group_scheduled`、`send_file_transfer_scheduled`、`receive_file_transfer_scheduled`、`ConnectionIo::direct`、`with_timeouts`、旧迁移 SQL 标记与 `M0.1 scaffold`。
  - 既有依赖方向/端口适配器/协议纯度/内核纯度/安全 off-toggle/业务默认集中守卫继续保留。

### 13.2 可重复基线

- 新增 `scripts/baseline.sh`（可执行），一键复现：
  1. 分页查询次数：`cargo test -p asend-store-sqlite --test storage_pagination_queue`（断言每页固定 3 个读批次，覆盖稳定游标/过滤/去重/同时间戳分页）；
  2. 分页内存：`cargo test -p asend-store-sqlite --test baseline_pagination -- --nocapture`（120 会话、每页 20、6 页，打印 `BASELINE pagination ...` 并断言每页 3 查询、RSS 增量 <64MiB）；
  3. 并发预算回收：`cargo test -p asend-core --test arc06_runtime`（连接/磁盘作业/队列/在途槽取消与退出归零、峰值分配）；
  4. 退出排空与端口释放：`cargo test -p asend-desktop --test arc07_http_lifecycle`（慢 HTTP 408、连接/请求上限 503、强停后端口可重新绑定、退出码 1）；
  5. 大文件稳态 RSS/延迟：release 构建 `asend-bench` 并运行 `m0-accept --file-bytes 16777216 --messages 20 --rounds 1 --block-bytes 65536 --sample-ms 10`，输出每轮 file_ms/失败数/P50-P99/RSS 采样 min/max/avg/HWM。
- 最终运行结果（`./scripts/baseline.sh`，退出 0）：
  - pagination：`conversations=120 page_size=20 pages=6 queries_per_page=3 total_queries=18 rss_before_kb=4416 rss_after_kb=4608 rss_delta_kb=192`
  - `arc06_runtime`：3 passed（预算回收/两发送端交错路由/大文件与小消息调度）
  - `arc07_http_lifecycle`：3 passed（连接/请求/超时限制、并发 start 唯一胜者、退出排空与端口释放）
  - `m0-accept`：`M0_ROUND round=1 file_ok=true file_ms=5540 file_bytes=16777216 messages=20 failures=0 p50_us=282 p95_us=435 p99_us=542 max_us=542 sender_peak_app_items=1 sender_peak_tx_slots=1 receiver_peak_tx_slots=0 rss_hwm_kb=8004 rss_samples=571 rss_min_kb=4548 rss_max_kb=7812 rss_avg_kb=7454`；`M0_SUMMARY rounds=1 file_bytes=16777216 messages=20 failures=0`
  - 说明：RSS 与耗时是单机 Linux 回环/本机文件系统采样，非长时间稳态/高并发/真实双机基准；不将回环结果写成双机验收。

### 13.3 死代码/旧路径清理与文档更新

- 删除 `crates/asend-core/src/app/groups.rs` 死函数 `#[allow(dead_code)] fn _unused(...)` 及仅为其保留的 `Value`/`StorageError` 导入。
- 更新 `crates/asend-bench/src/main.rs` 过期文案 `asend-bench (M0.1 scaffold)` → `asend-bench`，避免将当前基准入口标记为 M0.1 脚手架；删除 `tests/support.rs` 中无效的 `let members = ...; let _ = members;` 与未使用 `GroupMember` 导入。
- 移除 `crates/asend-store-sqlite/tests/ports_contract.rs` 顶部 `#![allow(dead_code)]`（clippy 验证无死代码）；`crates/asend-core/tests/support.rs` 作为被多个测试文件共享的适配模块保留 `#![allow(dead_code)]`（每个测试只用其中子集），但删除其中无效代码行。
- 删除旧/重复文档路径：`docs/asend/`（与根目录重复的启动模板/旧引用副本）与 `docs/asend_OpenCode开发指南.md`（与根指南重复）。保留只读 `reference/v0.10.1`、当前设计资料与历史外部评审包（后者为本地忽略资产，不由产品代码引用）。
- 新增 `docs/architecture.md`（crate 依赖表、feature 矩阵与安全不变量、配置规则、存储/协议版本记录、CI/基线、无兼容与回退说明、最新基线数字），并允许 git 跟踪（`.gitignore` 增加 `!/docs/architecture.md`）。
- 新增 `docs/adr/ADR-005-architecture-governance.md`（问题/候选/决定/验证结果/影响/可逆退出）；修订 ADR-001（协议测试路径迁至 `asend-protocol`）、ADR-002（纯域/TLS 边界与裁剪说明）、ADR-003（SQLite schema version=1、`SqliteWriter`/`SqliteReader` 取代单连接 Mutex 的历史描述）、ADR-004（blake3 在 kernel/core 的边界）。
- 版本记录已固化于 `docs/architecture.md`：SQLite `messages.db`/`files.sqlite` `user_version=1`；`bindings.json` v1 + `storage_revision`；`desktop-operations.json` v1；`desktop-relay.json` v2/settings v1；其他桌面投影 v1；协议 `asend/1` major/minor 1.1 候选修订（未冻结）；身份/TLS 规则与回退说明。

### 13.4 完整验证与记录

- `./scripts/ci-check.sh` 退出 0：
  - fmt/check/clippy `-D warnings` 通过；
  - architecture 21 项通过；
  - 六目标独立 feature check 通过；
  - minimal/mobile 真实 `cargo tree` 禁止依赖断言通过；
  - 全量 workspace 测试通过（见下表/日志）；
  - `openspec validate --all --strict` **127 passed, 0 failed**。
- `./scripts/baseline.sh` 退出 0（结果见 13.2）。
- 最终复跑标准检查退出码与全量测试数见下节。

## 通过验证

| 命令 | 退出码 | 结果 |
| --- | --- | --- |
| `./scripts/ci-check.sh` | 0 | fmt/check/clippy/architecture/feature check/cargo tree/全量测试/openspec 全部通过 |
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --all-targets --locked --offline` | 0 | 通过 |
| `cargo clippy --workspace --all-targets --locked --offline -- -D warnings` | 0 | 无警告 |
| `cargo test -p asend-core --test architecture --locked --offline` | 0 | 21 passed |
| `cargo test --workspace --locked --offline --no-fail-fast` | 0 | 79 个 test result 全 ok，合计 283 passed，0 failed |
| `./scripts/baseline.sh` | 0 | 分页/预算/退出/16MiB 文件 RSS 基线全部通过 |
| `openspec validate --all --strict` | 0 | 127 passed，0 failed |
| `git diff --check` | 0 | 无空白错误 |

## 未测项（NOT_RUN）

- `.github/workflows/ci.yml` 的实际 GitHub Actions runner 执行（本轮本地离线执行了同一 `scripts/ci-check.sh` 与 `scripts/baseline.sh`；workflow 语法与实际托管 runner 未验证）。
- Windows/macOS 实机构建/启动/锁/原子替换/信号/句柄/端口释放；非 root 权限/只读目录/真实掉电/强制终止/ENOSPC/EIO 注入。
- Android/iOS 真机宿主、真实浏览器/Tauri 宿主安全与外设/剪贴板/通知复验。
- 真实双机/弱网/独立实现互通、长时间高并发 RSS/内存稳定性、正式 10GB/大规模吞吐/容量基准；本轮基准仅为 16MiB 文件 + 20 条消息单机单轮基线。
- 发布签名/安装包/交叉编译与全 feature 组合穷举。
- 旧历史外部评审文档包（docs/asend_V0.9.x 等本地忽略资产）是否清理由操作者决定，不在本轮代码/版本控制变更内。

## 回退方式

- 删除 `scripts/ci-check.sh`、`scripts/baseline.sh`、`.github/workflows/ci.yml`、`docs/architecture.md`、`docs/adr/ADR-005-architecture-governance.md` 与 `.gitignore` 中 `!/docs/architecture.md`，还原 ADR-001/002/003/004 文本、`docs/asend/`/`docs/asend_OpenCode开发指南.md` 旧副本（如需从备份恢复）。
- 删除 `crates/asend-store-sqlite/tests/baseline_pagination.rs` 与 architecture.rs 新增的 3 项守卫；恢复 `crates/asend-core/src/app/groups.rs` 死函数与导入（如需严格回退；不建议保留死代码）。
- 还原 `crates/asend-bench/src/main.rs` 文案与 `tests/support.rs` 小改动；数据格式/schema/协议格式未变化，无需数据迁移。
- 回退前保留工作区备份；若回退 SQLite schema/JSON 版本相关变更需从一致性备份恢复（本轮未改 schema 版本）。

## 下一步

ARC-01～ARC-13 全部完成（63/63），未提交/未推送。建议下一步由操作者评审后按流程提交或归档 `arch-governance` 变更；真实平台/双机/断电/正式容量性能验收保持 NOT_RUN，需在具备对应环境后单独立卡。
