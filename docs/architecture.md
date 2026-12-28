# asend 架构与版本记录

更新时间：2026-12-25（ARC-13 收口）。本文件与 `docs/adr/ADR-005-architecture-governance.md` 是当前工程基线；设计原件仍以只读 `reference/v0.10.1` 为准。

## 1. Crate 与依赖方向

| crate | 角色 | 允许依赖（normal） | 禁止 |
| --- | --- | --- | --- |
| `asend-protocol` | 纯协议帧/消息编解码、输入预算、逻辑通道 | 无 | socket/文件/SQLite/TLS/tokio |
| `asend-kernel` | 纯领域类型、授权/预算/生命周期/证据、小端口、强类型配置 | `asend-protocol`, `blake3`, `getrandom`, `serde`, `serde_json` | 网络/TLS/rcgen/x509/rusqlite/core/adapter |
| `asend-core` | 应用服务、TLS 身份/配对、网络/调度/传输、JSON 仓储、文件 staging | protocol/kernel + 可选网络/TLS/文件依赖 | rusqlite、SQLite/SQL 记号、适配器 crate |
| `asend-store-sqlite` | SQLite schema/事务/读写连接/有界单写队列、文件传输适配器 | kernel/protocol/core + rusqlite；`transfer` feature 带 tokio | 应用规则/网络/TLS |
| `asend-cli` | 无头节点/CLI/文件命令启动入口 | protocol/kernel/core/store-sqlite（按 feature） | 直接 rusqlite |
| `asend-desktop` | 桌面 HTTP/运行时宿主启动入口（前端源码来自根目录 `ui/`，构建期按 manifest 嵌入） | protocol/kernel/core/store-sqlite（按 feature） | 直接 rusqlite |
| `asend-mobile` | 移动只读快照入口（库 + 示例） | protocol/kernel/core 基础/store-sqlite 消息适配器 | 网络/TLS/transfer 装配 |
| `asend-bench` | 故障/文件/消息/RSS 基准入口 | protocol/kernel/core/store-sqlite + tokio | 产品运行默认路径 |

入口 crate 是唯一 composition root：创建 `JsonBindingRepository`、`OperationRepository`、`SystemClock` 与 `SqliteMessageStoreFactory`/`SqliteTransferFactory` 并注入 `AppService`；业务组件不打开数据库、不直接读写绑定文件。

## 1.1 UI 多平台源码与组装边界

- `ui/shared/`：平台无关 DOM/弹窗辅助与基础样式；后续跨端共享 API client、组件与状态模块放在此。
- `ui/desktop/`：桌面端 HTML 壳、按职责拆分的 JS 源文件与桌面布局样式；不放在 Rust crate 目录内。
- `ui/manifest.txt`：唯一有序资源清单；`ui/loader.mjs` 用于 Node 浏览器测试组装，`crates/asend-desktop/build.rs` 据此生成 `include_str!` 资源并输出单一 `/app.js` 与 `/style.css`。
- 桌面平台传输/认证集中在 `ui/desktop/js/01-http-client.js::apiRequest`；业务源文件不直接调用 `fetch` 或重复注入会话令牌。
- 后续 Web/Android/iOS 目录规划为 `apps/{web,desktop,android,ios}` + 各自平台适配器/crate；Web 不复用桌面 loopback 令牌模型，移动端通过独立 FFI 桥接。当前仅完成桌面 Phase 1 拆分，其他平台壳/真机验收保持 `NOT_RUN`。

## 2. 构建能力矩阵与安全不变量

`asend_kernel::config::BuildProfile` 定义六个目标，所有目标保留 `binding_revocation`（绑定/撤销）与 `atomic_persistence`（原子持久化）；启用网络的 messaging/transfer/headless/desktop 额外保留 `tls_identity_verification`。

| profile | 入口/feature | 组件 | 裁剪重点 |
| --- | --- | --- | --- |
| minimal | `asend-cli --no-default-features --features minimal` | protocol/kernel/core 基础 + 持久化/绑定 | 无 tokio/TLS/rcgen/x509/SQLite/transfer |
| messaging | `asend-cli --no-default-features --features messaging` | + 网络 TLS、SQLite 消息、消息/群组/relay | 无文件传输/守护/桌面 |
| transfer | `asend-cli --no-default-features --features transfer` | + 文件传输/发现/文件命令 | 无 node 守护/桌面 |
| headless | `asend-cli`（默认 `headless`） | + node 守护/信号监督 | 无桌面 HTTP |
| desktop | `asend-desktop`（默认 `desktop`） | + 桌面 HTTP/静态资源/宿主 | 无独立 CLI 入口 |
| mobile | `asend-mobile`（默认 `mobile`） | core 基础 + 消息 SQLite + 只读快照 | 无 tokio/TLS/transfer/桌面 |

约束：
- `identity.rs`、`app/bindings.rs`、`persist.rs`、`data_dir.rs`、`binding_repository.rs`、`operations.rs` 不在 `cfg(feature)` 下关闭；禁止 `insecure`/`skip_tls`/`no_verify`/`disable_tls`/`disable_revocation`/`disable_persistence` feature。
- workspace 整体构建会合并 feature（例如把 `.asend-core/full` 合并进移动端构建）；裁剪验证必须用独立 `CARGO_TARGET_DIR` + `-p <pkg> --no-default-features --features <profile>`，并以 `cargo tree` 复核真实依赖。ARC-12 证据见 `evidence/arc12-build-profiles-001.md`。

## 3. 配置与启动校验

- 纯常量/类型化配置位于 `asend-kernel::config`：`RuntimeConfig`、`RuntimeKey`、`RuntimeOverrides`、`ConfigSource`、`ConfigError`、`DesktopHttpConfig`、`CapabilityProfile` 与集中默认超时/容量/文件名。
- 配置来源规则：仅 `Default` 与 `Cli` 受支持；`Environment`/`File` 显式拒绝；未知/重复/空值/越界/非法 CLI 值在启动或 `config-check` 阶段拒绝。
- 启动入口：CLI `capabilities`/`config-check`，desktop `capabilities` 与 serve 配置校验，mobile `BUILD_PROFILE`/`capability_summary` 与 `examples/snapshot`。
- 业务能力配置使用 `CAPABILITY_MESSAGING`/`CAPABILITY_GROUP`/`CAPABILITY_RUNTIME`/`CAPABILITY_FILE_SEND`/`CAPABILITY_FILE_TRANSFER`，默认 `DEFAULT_MAX_CONTROL = 65536`；新旧业务路径不再手写 65536/120s/300s/3600s/5s/250ms/100ms 等散落默认值。

## 4. 存储、协议与版本记录

| 域 | 权威实现 | 版本/格式 | 兼容策略 |
| --- | --- | --- | --- |
| 消息/投递 SQLite | `asend-store-sqlite::message_store` | `messages.db`，`PRAGMA user_version=1`，WAL + synchronous=FULL | 旧/未知版本拒绝且不改写；只读不建表/不迁移 |
| 文件传输 SQLite | `asend-store-sqlite::file_manager`/`file_repository` | `files.sqlite`，`user_version=1` | 旧/未知版本拒绝且不改写 |
| 绑定 | `asend-core::binding_repository` | `bindings.json`，`format_version=1` + `storage_revision` | 修订冲突/损坏/未知版本拒绝 |
| 操作 | `asend-core::operations` | `desktop-operations.json`，`format_version=1` | 同 ID 异文/版本冲突拒绝；无旧分域文件兼容 |
| 桌面接力 | `asend-core::app::relay` | `desktop-relay.json` v2、settings v1 | 旧 v1 不迁移；旧分域 operations 文件启动失败 |
| 其他桌面投影 | `asend-core::app::{preferences,contacts,assistant,notices,members,inbox}` | 各域 `format_version=1` | 严格字段校验、损坏/未知版本拒绝 |
| 身份/证书 | `asend-core::identity` + kernel 数据类型 | Ed25519 自签 X.509 v3，密钥文件权限 0600，TLS 1.3 | 证书规则/SPKI pin/撤销失败即拒绝，不关闭校验 |
| 协议 | `asend-protocol` | 原生 `asend/1`，major=1、minor=1（候选修订，未冻结） | 无旧版本兼容；严格字段校验/预算 |
| 内存端口/预算/证据 | `asend-kernel` | `OperationState` Prepared/Running/Saved/Unknown/Failed；`LoadControl`/`NodeBudget` | 证据与预算只经 port 注入，内核无基础设施 |

SQLite 写路径：有界单写队列 `SqliteWriter`（容量 64）执行短 `BEGIN IMMEDIATE` 事务；读路径走只读 `SqliteReader`；网络/文件/哈希等待在事务外，分页固定 3 个读批次，取消/退出归还连接/磁盘/Rx 槽/字节预算。

## 5. 自动化架构守护与 CI

- 架构测试：`crates/asend-core/tests/architecture.rs`（使用 `cargo metadata` 与 `cargo tree` 验证真实依赖方向、feature 隔离、协议/内核纯净、端口/适配器边界、禁止直发包装器/旧迁移标记、业务默认集中、启动能力入口、CI/文档存在）。
- CI 入口：`scripts/ci-check.sh`（fmt/check/clippy/architecture/独立六目标 feature check/cargo tree 禁止依赖/全量测试/openspec strict）；`.github/workflows/ci.yml` 固定 rustc/cargo 1.96.0 并调用脚本；openspec CLI 缺失时记录 NOT_RUN 而非伪造通过。
- 资源基线：`scripts/baseline.sh` 复现分页查询次数/内存（`storage_pagination_queue` + `baseline_pagination`）、并发预算回收（`arc06_runtime`）、退出排空/端口释放（`arc07_http_lifecycle`）与大文件传输稳态 RSS/延迟（`asend-bench m0-accept`）。基线结果记录在 `evidence/arc13-governance-closeout-001.md`。
- 最近单机 Linux 基线（2026-12-25，未含 Windows/macOS/双机）：分页 120 会话/每页 20 条 → 6 页、每页固定 3 读批次、共 18 次读查询，RSS 增量 192 KB；16 MiB 文件 + 20 条消息 1 轮传输 → file_ms=5540、messages=20、failures=0、P50=282µs、P95=435µs、P99=542µs、RSS samples=571（min=4548 KB、max=7812 KB、avg=7454 KB、HWM=8004 KB）。
- 本地验收补充（2026-12-25，`evidence/local-acceptance-001.md`）：非 root（uid 65534）运行 73 个非架构测试二进制合计 262 passed；`actionlint` 校验 workflow 通过；release bench 1 GiB + 10000 消息与 10 GiB + 10000 消息各 1 轮均 failures=0（10 GiB：file_ms=171936、P50=233µs、P95=547µs、P99=2138µs、RSS HWM=69428 KB）；真实托管 runner/跨平台/双机/断电/长时稳态仍 NOT_RUN。

## 6. 无向前兼容与回退说明

- 不保留旧数据库迁移、旧 JSON 兼容分支、旧 API/CLI 参数或旧模块路径 re-export；旧格式显式拒绝并提示备份/重置，不静默覆盖用户数据。
- 回退构建/crate 治理：按 ARC-10/11/12 证据恢复旧依赖/入口并迁回源码；数据 schema/格式不变时无需迁移。回退 SQLite schema v1 需从一致性备份恢复，禁止直接覆盖旧库。
- 每项任务均有独立 `evidence/arc*.md` 记录失败到通过、命令退出码、NOT_RUN 与回退路径；`WORK.md` 保存完整执行轨迹。
- 本地验收补充（2026-12-25，`evidence/local-acceptance-002.md`）：Windows GNU 目标全 workspace check、clippy `-D warnings` 与 release 交叉构建通过（仅编译/链接未运行）；512 KiB tmpfs 真实 ENOSPC 注入下桌面 preferences 原子持久化回滚且无临时文件、SQLite 群组写入报错后旧数据可读并可重试恢复；1 GiB + 10000 消息 3 轮 failures=0，RSS HWM 第 2/3 轮稳定在约 121 MB；真实 Windows 运行/双机/断电/EIO/长时稳态仍 NOT_RUN。
- 本地验收补充（2026-12-25，`evidence/local-acceptance-003.md`）：进程内 LD_PRELOAD 注入真实 EIO（errno 5）下桌面 JSON 与 SQLite WAL 写入均返回明确错误、旧状态保持可读且重试恢复；10 GiB + 10000 消息 2 轮 failures=0（P99=804/1392µs，RSS HWM 两轮均 93684 KB）；声明 feature 子集 50/50 编译通过；`x86_64-unknown-linux-musl` 全 workspace 静态 release 构建与 `capabilities`/`config-check` 冒烟通过；真实断电/介质、Windows/macOS 运行、双机、10 分钟长时稳态与发布签名仍 NOT_RUN。
- 本地验收补充（2026-12-25，`evidence/local-acceptance-004.md`）：真实 Windows Chrome（经 WSL）运行前端契约、四视口布局与双真实 desktop serve + 101 消息/文件 + CDP 交互/AX/模拟高 DPI 全部通过，修复 live_browser 等待历史加载的测试竞态；Android NDK 27 `aarch64-linux-android` 全 workspace check/clippy `-D warnings`/release 构建与 mobile 示例构建通过（ARM64 PIE，仅交叉编译未真机运行）；Tauri/真机/APK/iOS 仍 NOT_RUN。
- 本地验收补充（2026-12-25，`evidence/local-acceptance-005.md`）：Android 其余 ABI（armv7/i686/x86_64）workspace release 与 mobile examples 构建通过（四个已装目标全通过，未真机）；10 GiB + 10000 消息 3 轮 failures=0（523.26s，约 8.7 分钟，RSS HWM 106/127/132 MB）；`unshare -n` + `tc netem 20ms/1% loss` 单机弱网模拟下 A06 故障恢复 4 项通过；严格 10 分钟稳态、真实双机/弱网与真实设备仍 NOT_RUN。
- 本地验收补充（2026-12-25，`evidence/local-acceptance-006.md`）：经 WSL Windows interop 在真实 Windows 内核验证 MinGW release：CLI/desktop capabilities、SQLite 群组、桌面 preferences 原子持久化/重启、邀请身份生成、数据目录写锁竞争与释放、TLS 文件+消息基准（16/64 MiB，failures=0）通过；MinGW Windows 测试二进制首跑 201 passed，修复 3 个 store-sqlite 测试清理前未 drop 句柄（Windows os error 32）后其 21 项通过；其余 16 个交叉运行测试二进制受 Linux 路径/cargo 环境限制，原生 Windows 全量测试仍 NOT_RUN。
- 本地验收补充（2026-12-25，`evidence/local-acceptance-007.md`）：原生 Windows MSVC 全 workspace 构建（VS18 vcvars64、rustc 1.96.0、`-j 1`/`CARGO_INCREMENTAL=0`）并全量测试通过（79 results、270 passed，0 failed；14 个 Unix-only 测试未编译）。修复 Windows 暴露的问题：异步入口栈固定为 8 MiB（kernel `RUNTIME_THREAD_STACK_BYTES`，CLI/desktop/bench 使用独立栈线程 + Tokio worker stack）；discovery 忽略 UDP reset/refused 瞬时错误；HTTP 响应关闭前按 `close_drain_timeout` 排空未读请求；测试清理前及时 drop SQLite 句柄。Linux ci-check/baseline 仍全部通过。
- 本地验收补充（2026-12-25，`evidence/local-acceptance-008.md`）：严格 ≥600s 长时稳态通过：单进程回环 `asend-bench m0-accept` 4 轮 × 10 GiB 文件 + 10000 条消息连续运行 604s、failures=0（累计 40 GiB/40000 消息），每 100ms RSS 采样 HWM 76/120/120/133 MB、后两轮均值约 110 MB 趋稳；第 4 轮 P99 毛刺 15571µs 但消息全部成功。仍不等同真实双机/弱网、断电介质或 Windows 长时高并发基准。
- 本地验收补充（2026-12-25，`evidence/local-acceptance-009.md`）：SIGKILL 强杀演练发现崩溃遗留 `.NAME.<pid>.<counter>.tmp` 会跨重启累积（40 周期峰值 30 个），正式 JSON 始终完整且锁可释放；先写失败测试后实现可写 `DataDir` 持独占锁时清理严格匹配的遗留临时文件（不误删正式/用户/非匹配文件，阻塞第二写者不清理）。修复后 40 周期峰值 1 个、最终重启清零；SQLite 32 成员 100 次宽窗强杀（51 次 SIGKILL/49 次完成）与单成员 80 次强杀均 integrity ok、epoch/成员完整且可继续写入。Linux ci-check（307 passed）/baseline、Windows GNU clippy、原生 Windows 定向 7 项通过；真实断电/介质、Windows/macOS 强杀、双机/弱网等仍 NOT_RUN。
- 本地验收补充（2026-12-25，`evidence/local-acceptance-010.md`）：用户授权推送后触发 GitHub Actions 托管 runner（ubuntu-latest，rustc/cargo 1.96.0）。依次修复脚本可执行模式/离线依赖预取、runner rustfmt/clippy 组件、以及被 gitignore 的 `reference/` 契约向量在 CI 缺失问题（在仓库 tests/fixtures 放置与只读 reference 逐字节/SHA-256 一致的 wire.json/credit.json 副本，不改参考原件）。最终 run `51759757696`（提交 `9701d10`）**通过**（3m37s）：ci-check 307 passed、architecture 22、六目标 feature/cargo tree，baseline 分页 RSS +148 KB、16 MiB file_ms=197 failures=0；runner 无 openspec CLI 记为 NOT_RUN。
