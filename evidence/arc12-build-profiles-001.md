# arc12-build-profiles-001

2026-12-25，仓库 HEAD `d597267`，工作目录 `/mnt/e/projects/asend`，任务：ARC-12 构建能力裁剪与配置化。工具链 rustc/cargo 1.96.0、OpenSpec 1.3.1、Linux x86_64 容器（root，离线 `--locked --offline`）。

## 先写失败测试与首次失败

实现前写入并运行新增行为/架构测试，均真实失败：

- `crates/asend-kernel/tests/build_config.rs` 3 项：初跑编译失败退出 101，`asend_kernel::config` 缺少 `BuildProfile`/`Component`/`SecurityGuarantee`/`BUILD_PROFILES`/`CapabilityProfile` 常量与 `RuntimeConfig`/`RuntimeOverrides`/`ConfigSource`/`ConfigError`。
- `crates/asend-cli/tests/arc12_config.rs` 2 项：初跑 2 failed（退出 101），`capabilities` 与 `config-check` 子命令未实现，返回 usage 退出码 2。
- `crates/asend-desktop/tests/arc12_profiles.rs` 1 项：初跑 1 failed（退出 101），`asend-desktop capabilities` 返回 usage 退出码 2。
- `crates/asend-mobile/tests/profile.rs` 1 项：初跑编译失败退出 101，缺少 `asend_mobile::{BUILD_PROFILE, capability_summary}`。
- `crates/asend-core/tests/architecture.rs` 新增 3 项：初跑 3 failed/15 passed（退出 101）：`asend-core missing feature default`（feature 矩阵缺失）；`app/files` 仍硬编码 `65_536` 等散落默认值；启动入口缺少 `capabilities`/`config-check` 与配置来源校验。

实现后以上测试全部通过；架构测试最终 18 项通过。

## 实现变更

### 12.1 构建能力矩阵、强类型配置与来源校验

- `crates/asend-kernel/src/config.rs` 新增纯配置/能力模型：
  - `BuildProfile::{Minimal,Messaging,Transfer,Headless,Desktop,Mobile}`、`Component`、`SecurityGuarantee`、`BuildProfileDef`、`BUILD_PROFILES`；矩阵定义每个 profile 的组件与安全保证：所有 profile 保留 `BindingRevocation` + `AtomicPersistence`；启用网络/TLS 的 `messaging`/`transfer`/`headless`/`desktop` 必须保留 `TlsIdentityVerification`；`minimal` 不含网络/TLS/SQLite/messaging/transfer/desktop HTTP；`mobile` 不含网络/TLS/transfer。
  - `BuildProfile::parse/name/definition/summary_line`；启动入口统一输出 `profile=... components=... security=...`。
  - `ConfigSource::{Default,Cli,Environment,File}` 与规则：仅 `Default`/`Cli` 为受支持来源；`Environment`/`File` 显式返回 `UnsupportedSource`。
  - `RuntimeConfig`（从 core `runtime.rs` 移入 kernel，保持字段/默认值）新增 `validate()`：并发 1..=100000、采样间隔>0、退出超时>0。
  - `RuntimeKey`（`--concurrency`/`--sample-ms`/`--shutdown-ms`）与 `RuntimeOverrides::set/apply_cli_flag/resolve`：拒绝未知键、重复键、空值、非法整数、越界与不支持的来源；`ConfigError` 提供明确分类。
  - `CapabilityProfile` 强类型业务能力配置：`CAPABILITY_MESSAGING`、`CAPABILITY_GROUP`、`CAPABILITY_RUNTIME`、`CAPABILITY_FILE_SEND`、`CAPABILITY_FILE_TRANSFER`，统一 `DEFAULT_MAX_CONTROL=65_536`；`BusinessConfig::from_profile` 消费类型化配置。
  - `DesktopHttpConfig::DEFAULT/validate()` 集中桌面 HTTP/运行时/连接读/发现排空超时与限额。
  - 集中新增业务默认：`DEFAULT_MESSAGE_TTL_SECONDS`、`DEFAULT_FILE_BLOCK_BYTES`、`DEFAULT_PAIRING_WINDOW`、`DEFAULT_PAIRING_CONFIRM_TTL`、`DEFAULT_TRUST_TTL`、`DEFAULT_RELAY_TIMEOUT`、`DEFAULT_RELAY_RETRY_DELAY`、`DEFAULT_RELAY_CONFIRM_WINDOW_MS`、`DEFAULT_MESSAGE_SEND_TIMEOUT`、`DEFAULT_GROUP_SEND_TIMEOUT`、`DEFAULT_MESSAGE_RETRY_DELAY`、`DEFAULT_SEND_RETRY_DELAY`、`DEFAULT_CONNECTION_SHUTDOWN_GRACE`、`DEFAULT_DISCOVERY_BROWSE_TIMEOUT`、`DEFAULT_DISCOVERY_IDLE_WAIT`、`DEFAULT_DISCOVERY_DRAIN_TIMEOUT`、`DEFAULT_PAIRING_HANDSHAKE_STEP`、`DEFAULT_RUNTIME_ERROR_BACKOFF`、`DEFAULT_CONNECTION_READ_TIMEOUT`、`DEFAULT_STORAGE_BUSY_TIMEOUT`、`DEFAULT_STORAGE_QUEUE_CAPACITY`、`MAX_CONTROL_FRAME_BYTES`/`MIN_CONTROL_FRAME_BYTES`。
- `NodeSnapshot`/`read_snapshot` 移入 `asend_kernel::ports`（纯领域/端口，移动端无需网络模块），桌面/CLI/移动直接更新导入，无兼容 re-export。
- 启动配置来源校验落地：
  - CLI `node` 参数解析改用 `RuntimeOverrides` + `RuntimeConfig::resolve`（重复/非法/越界统一失败）；
  - CLI 新增 `config-check` 启动校验入口：成功输出 `config ok concurrency=... sample_ms=... shutdown_ms=...`，非法/重复/未知参数退出 2；
  - CLI 新增 `capabilities` 启动入口；
  - desktop `serve` 启动时校验 `DesktopHttpConfig::default().validate()`，并新增 `asend-desktop capabilities` 入口；
  - mobile 新增 `BUILD_PROFILE`/`capability_summary()` 与 `examples/snapshot.rs` 启动/快照入口。

### 12.2 可选组件 feature 裁剪、启动入口与去散落默认值

- `asend-core` features：`default=["full"]`、`full=["messaging","transfer","headless"]`、`network`（启用 tokio/tokio-rustls/rustls/rcgen/x509-parser/sha2/time）、`messaging=["network"]`、`transfer=["messaging","dep:blake3"]`、`headless=["network"]`。
  - `lib.rs` 对 network/transfer/headless 模块做 `#[cfg(feature)]` 门控；基础 core 仅保留 application 本地服务、持久化、绑定仓储、操作仓储、数据目录、assistant/persist 等（仅依赖 kernel/protocol/getrandom/serde/serde_json）。
  - `app/mod.rs` 对 `files`(transfer)、`groups`/`messages`/`relay`(messaging)、网络身份/调用者校验(网络)门控；新增 `open_local`/`with_local_ports` 供无 transfer 组合（mobile 或特征合并）使用；transfer 只经 transfer feature 字段/方法暴露。
  - 组存储查询（list/load/save/revoke group）下沉到基础 `app/query.rs`，避免基础应用层依赖网络/群发模块。
  - `identity.rs`、`app/bindings.rs`、`persist.rs`、`data_dir.rs`、`binding_repository.rs`、`operations.rs` 无任何 `cfg(feature)` 安全关闭分支；架构守卫扫描保证安全语义不可裁剪，并禁止 `insecure`/`skip_tls`/`no_verify`/`disable_tls`/`disable_revocation`/`disable_persistence` 等 opt-out feature。
- `asend-store-sqlite` features：`default=["transfer"]`、`transfer=["asend-core/transfer","dep:tokio"]`；`file_manager`/`file_repository` 及文件导出受 transfer 门控，`tokio` 随 transfer 可选；无 transfer 时仅编译消息 SQLite 适配器。
- `asend-cli` features：`default=["headless"]`、`minimal=["dep:asend-core"]`、`messaging=[...]`、`transfer=["messaging", ...]`、`headless=["transfer", ...]`；`asend-core`/`asend-store-sqlite`/`tokio` 可选。主入口按 feature 门控：
  - `minimal`：无 tokio/TLS/SQLite，仅 `capabilities`/`config-check` 启动校验；
  - `messaging`：`AppService::open_local`（无 transfer 装配），console/group/pair/send/send-group 命令，无文件传输命令与 node 守护；
  - `transfer`：加入 `file_cli` 与 send-file/receive-file/discover；
  - `headless`：加入 `node` 守护与信号监督。
- `asend-desktop` features：`default=["desktop"]`、`desktop=["asend-core/headless","asend-core/transfer","asend-store-sqlite/transfer"]`；依赖 core/sqlite 均 `default-features=false`，避免隐式默认。
- `asend-mobile` features：`default=["mobile"]`，核心/sqlite 均 `default-features=false`，只用 `AppService::open_local` 只读快照，不装配 transfer/TLS 网络组件。
- `asend-bench` 显式 `bench` feature（`asend-core/full` + `asend-store-sqlite/transfer`）。
- 移除业务路径散落默认值（架构测试扫描核心/桌面/CLI 指定业务文件禁止 `65_536`、120s/300s/3600s/5s/250ms/100ms 等硬编码）：
  - app files/messages/groups/relay/bindings、desktop runtime/messages_api/pairing_api/files_api、CLI node/file_cli、bench 改用 `CapabilityProfile`/集中常量；
  - sqlite adapter 统一使用 busy timeout 常量与队列容量常量；
  - relay 确认窗口、配对握手步长、发现浏览/空闲等待、运行时错误退避、连接关闭宽限、连接读超时、HTTP 配置等集中到 kernel config。
- 启动入口在四种 CLI profile 与 desktop/mobile 上均可输出各自 profile/组件/安全保证；配置校验在 minimal/messaging/transfer/headless/desktop/mobile 各自入口保留。

### 12.3 独立构建与对比证据

所有构建均使用独立 `CARGO_TARGET_DIR=/tmp/opencode/arc12-target/<profile>`，并显式 `-p <pkg> --no-default-features --features <profile> --locked --offline --release`，避免 workspace 整体构建的 feature 合并污染；依赖树使用同参数 `cargo tree --edges normal --prefix none` 独立核对。

#### 依赖树与二进制/构建时间

| profile | 构建命令（feature） | 构建退出 | 构建时间 | 二进制 | 体积(bytes) | 唯一依赖包数 | 关键依赖 |
| --- | --- | --- | --- | --- | --- | --- | --- |
| minimal | `asend-cli --no-default-features --features minimal` | 0 | 5.22s | `target/.../release/asend-cli` | 471,872 | 22 | 仅 protocol/kernel/core 基础 + serde/json/getrandom/blake3；无 tokio/rustls/rcgen/x509/sha2/time/rusqlite/asend-store-sqlite |
| messaging | `asend-cli --no-default-features --features messaging` | 0 | 41.67s | `release/asend-cli` | 8,157,736 | 81 | + asend-store-sqlite/rusqlite/tokio/rustls/tokio-rustls/rcgen/x509-parser/sha2/time/ring |
| transfer | `asend-cli --no-default-features --features transfer` | 0 | 43.83s | `release/asend-cli` | 9,153,456 | 81 | 依赖集合同 messaging；链接文件传输/发现/调度代码 |
| headless | `asend-cli --no-default-features --features headless` | 0 | 45.30s | `release/asend-cli` | 9,393,776 | 81 | 同 transfer + node 守护/信号路径 |
| desktop | `asend-desktop --no-default-features --features desktop` | 0 | 53.14s | `release/asend-desktop` | 10,569,432 | 81 | + asend-desktop HTTP/静态资源/运行时宿主 |
| mobile | `asend-mobile --no-default-features --features mobile --example snapshot` | 0 | 34.59s | `release/examples/snapshot` | 3,579,824 | 32 | asend-mobile + core 基础 + store-sqlite/rusqlite；无 tokio/rustls/tokio-rustls/rcgen/x509/sha2/time/asend-desktop |

补充：
- `minimal` 依赖树 `cargo tree` 验证无 tokio/rustls/tokio-rustls/rcgen/x509-parser/sha2/time/rusqlite。
- `mobile` 依赖树验证无 tokio/rustls/tokio-rustls/rcgen/x509-parser/sha2/time；仍保留 rusqlite 以打开本地只读消息库。
- `messaging`/`transfer`/`headless` 依赖集合相同（均需 TLS/网络与 SQLite），差异体现在编译进二进制的组件代码与体积/构建时间；`desktop` 额外链接桌面 crate。
- 实际观察到 **workspace feature 合并污染**：在工作区整体 `cargo check --workspace`/`cargo test --workspace` 中，`asend-core` 的 `default=full` 会统一开启 transfer 等 feature，移动端目标在该上下文中也能看到 transfer 代码路径；因此要求裁剪验证必须使用独立 `-p` + `--no-default-features --features` + 独立 `CARGO_TARGET_DIR`，本记录的依赖树与体积累计均来自独立 target 目录，不采用 workspace 合并结果。`AppService::open_local` 在 transfer 被合并开启时也可用（无 transfer 端口时显式返回不可用），但不改变 mobile 独立构建不包含 transfer 组件的结论。

#### 冷启动与 RSS

方法：Linux 容器同一主机；冷启动为预热 1 次后 31 次 `perf_counter` 计时的中位数（含进程启动），RSS 为 5 次 `/usr/bin/time -v` 的 `Maximum resident set size` 最大值。`cap` 为 `capabilities` 启动入口；`startup` 为该 profile 的常用立即退出入口：minimal `config-check --concurrency 8`，messaging/transfer/headless `console --data-dir <只读测试数据目录>`，desktop `--data-dir <目录>` 快照助手，mobile `snapshot snapshot --data-dir <目录>`。测试目录由 headless 构建的 `group-save` 初始化（`messages.db`）。

| profile | cap 冷启动中位 | cap RSS 最大 | startup 冷启动中位 | startup RSS 最大 |
| --- | --- | --- | --- | --- |
| minimal | 2.27 ms | 1,920 KB | 2.49 ms | 1,920 KB |
| messaging | 6.11 ms | 4,032 KB | 6.36 ms | 6,144 KB |
| transfer | 5.15 ms | 4,032 KB | 6.10 ms | 6,528 KB |
| headless | 5.25 ms | 4,032 KB | 5.27 ms | 6,720 KB |
| desktop | 4.65 ms | 4,032 KB | 5.17 ms | 6,720 KB |
| mobile | 1.97 ms | 2,688 KB | 3.29 ms | 4,800 KB |

说明：这些数字仅覆盖单机 Linux 下上述入口的进程启动/配置校验/只读快照路径，不能推导长期运行节点或高并发内存表现；未执行长时间 RSS 增长、网络压力、Windows/macOS 进程启动或真实移动宿主测量（见 NOT_RUN）。

### 安全语义回归

- 架构测试 18 项通过：包含 build profile 矩阵与安全不变式、feature 隔离、无安全 opt-out feature、安全关键源文件无 `cfg(feature)`、业务路径无散落默认值、启动入口能力输出、依赖方向检查。
- 裁剪 feature 下的安全行为测试：
  - `cargo test -p asend-core --no-default-features --features messaging --test pairing --test business_session --locked --offline` → 20 passed（TLS 身份/证书/撤销/绑定/协议校验）；
  - `cargo test -p asend-core --no-default-features --features transfer --test pairing --test business_session --locked --offline` → 20 passed；
  - `cargo test -p asend-mobile --no-default-features --features mobile --locked --offline` → 3 passed（profile 1 + instance 2，含损坏库拒绝覆盖/只读恢复）。

## 通过验证

| 命令 | 退出码 | 结果 |
| --- | --- | --- |
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --all-targets --locked --offline` | 0 | 通过 |
| `cargo clippy --workspace --all-targets --locked --offline -- -D warnings` | 0 | 无警告 |
| `cargo test --workspace --locked --offline --no-fail-fast` | 0 | 78 个 test result 全 ok，合计 279 passed，0 failed |
| `cargo test -p asend-kernel --locked --offline` | 0 | 6 passed（新增 build_config 3 + domain_kernel 3） |
| `cargo test -p asend-cli --test arc12_config --offline` | 0 | 2 passed |
| `cargo test -p asend-desktop --test arc12_profiles --offline` | 0 | 1 passed |
| `cargo test -p asend-mobile --no-default-features --features mobile --locked --offline` | 0 | 3 passed |
| `cargo check -p asend-cli --no-default-features --features {minimal,messaging,transfer,headless} --locked --offline` | 0 | 四目标全部通过 |
| `cargo check -p asend-desktop --no-default-features --features desktop --locked --offline` | 0 | 通过 |
| `cargo check -p asend-mobile --no-default-features --features mobile --example snapshot --locked --offline` | 0 | 通过 |
| 六目标 independent release 构建（见上表） | 0 | 全部成功 |
| `openspec validate --all --strict` | 0 | 127 passed，0 failed |
| `git diff --check` | 0 | 通过 |

## 未测项（NOT_RUN）

- Windows/macOS 实机启动、文件锁/原子替换/句柄/信号/端口释放、平台条件编译目标（仅 Linux x86_64 验证）。
- 非 root 权限/只读目录/真实掉电/强制终止/ENOSPC/EIO 注入下的配置与持久化安全语义复验。
- Android/iOS 真机宿主、真实浏览器/Tauri 宿主安全复验。
- 真实双机/弱网/独立实现互通在裁剪构建（minimal/messaging/transfer/headless/desktop/mobile）上的互通测试（本轮裁剪行为测试只做单机回环与单元/集成验证）。
- 长时运行节点/桌面 HTTP 服务的 RSS 稳定性、并发连接/慢客户端/大文件传输性能基准；本轮 RSS/冷启动仅测立即退出入口。
- 签名发布、安装包、交叉编译与发布流水线；feature 组合矩阵的全组合穷举（只测矩阵声明的 6 个目标）。
- 旧版本数据/API 兼容（按变更约束不保留兼容层）。

## 回退方式

- 移除 `asend-core`/`asend-store-sqlite`/`asend-cli`/`asend-desktop`/`asend-mobile`/`asend-bench` 的 feature 声明与 optional 依赖，恢复原默认依赖与无条件模块/命令编译；恢复 `connection_io.rs` 等方法无条件编译、CLI `main` 原单一入口与 `AppService::open` 装配（含 mobile 的 transfer 参数）。
- 删除 kernel `build_config.rs`、CLI `arc12_config.rs`、desktop `arc12_profiles.rs`、mobile `profile.rs` 与 architecture 的 3 项 ARC-12 守卫；保留或按需删除 kernel `BuildProfile`/`ConfigSource`/`RuntimeOverrides`/`CapabilityProfile` 与集中常量。
- 将 `RuntimeConfig`/`NodeSnapshot` 与业务默认值常量迁回原 core 位置并还原各业务路径硬编码（不影响数据格式/schema；SQLite `user_version` 与 JSON 版本未变化，无数据迁移）。
- 回退前保留当前工作区备份；确认无旧 feature 构建产物被误用。

## 下一步

按顺序推进 ARC-13（架构守护、基线与收尾清理），补充最小 feature 构建自动化检查、性能/资源基线固化与最终死代码/旧文档清理。
