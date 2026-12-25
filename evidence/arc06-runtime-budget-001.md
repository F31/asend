# arc06-runtime-budget-001

2026-12-25，仓库 HEAD `d597267`，工作目录 `/mnt/e/projects/asend`，任务：ARC-06 节点预算、统一监听与调度接入。工具链 rustc/cargo 1.96.0、OpenSpec 1.3.1、Linux（root）。

## 失败测试（实现前/首次运行）

新增 `crates/asend-core/tests/arc06_runtime.rs`（3 项）：

- 单一数据监听接受者：两个已授权发送端交错建立控制与数据连接，Receiver 只运行一个 `DataAcceptor`，按 transfer_id 与已验证对端身份路由；两个文件均 SAVED、输出内容正确、路由表归零。
- 预算上限与释放：连接许可达到上限后拒绝、磁盘作业许可达到上限后拒绝，取消 in-flight 文件块后 Tx 槽位归零；多会话共享全局预算且设备/端点上限仍生效；退出后 app/control/tx/rx/in-flight 全部归零。
- 小消息与文件大块共享调度：文件块占满并发时完成一个块后小消息可被调度，不因排队文件块饥饿；完成/释放后预算归零。

测试先于对应实现写入；最小实现后首次定向运行：`single_data_acceptor_routes_two_authorized_senders_interleaved` 通过，另两项因测试对每端点 64 项上限计数差一、并发 in-flight 计数假设失败而失败（非产品缺陷），修正夹具后 3 项全部通过。全量首跑 `m0_4_file_timeouts` 另有 2 项失败：测试辅助函数忽略测试自定义的 load 预算（manifest/文件槽位测试），改为在测试适配层使用传入的 LoadControl 后通过。

既有文件/群组测试适配层新增 `crates/asend-core/tests/support.rs`，仅测试侧将旧调用形态映射到新的 `FileTransferService`/`RuntimeContext`/`DataAcceptor`，产品代码中旧 API 已删除。

## 实现变更

- `NodeRuntime` 与 `RuntimeContext`
  - `RuntimeContext` 统一持有 `Arc<LoadControl>`、唯一 `TrafficScheduler`、`DataRouter`；`NodeRuntime::context()` 提供共享上下文。
  - `NodeRuntime` 使用内部可变状态持有业务监听、数据监听、数据接受器与采样任务，可被 `Arc` 共享；新增 `listen_data`、`data_local_addr`、`start_data_acceptor`、`reset_for_start`、`context`、`data_router`。
  - 启动数据接受器后单一任务持有数据监听器；退出时停止接受器并等待任务结束；桌面 runtime start/stop 复用同一个 `Arc<NodeRuntime>` 与上下文，重启通过 `reset_for_start` 重置生命周期并重建采样任务。
- 单一数据监听与路由（`data.rs`）
  - 新增 `DataRouter` / `DataRoute`：接收任务按 transfer_id 与可选期望对端证书指纹注册路由，`DataRoute::Drop` 自动注销。
  - 新增 `DataAcceptor`：唯一接受循环持有数据 TcpListener；对每个 TCP 连接在准入上限 `DEFAULT_DATA_HANDSHAKE_LIMIT=8` 内完成 TLS 握手，读取首帧 `Open` 获取 transfer_id，按已验证对端身份与 transfer_id 路由到等待任务；连接许可随 DataChannel 生命周期持有并释放。超限握手直接丢弃，不无界 spawn。
  - `DataChannel::accept_tcp` 使用无预置期望指纹的服务器配置完成双向证书校验，提取对端 SPKI 指纹，并把已读 Open 帧预置回读缓冲以便原接收状态机校验 ticket 与 epoch。
  - 文件接收不再向多个任务传递 TcpListener，也不再由多个任务同时 accept。
- 文件传输 API 收敛
  - 新增 `FileTransferService` + `TransferOptions { timeouts, policy, confirmation }`，提供 `send`、`resume`、`receive`、`receive_from_offer` 四个统一入口；显式接收 `RuntimeContext`、调度 endpoint/target 与选项。
  - 删除直发版本 `send_file_transfer`/`resume_file_transfer`/`receive_file_transfer`、所有 `_scheduled`/`_with_timeouts`/`_with_policy`/`_with_confirmation` 组合包装以及 `ConnectionIo::direct`；`ConnectionIo` 只保留调度路径。
  - 群组发送收敛为单一 `dispatch_fixed_group(..., context: &RuntimeContext, endpoint_keys)`，删除 `dispatch_fixed_group_scheduled` 与直发分支；所有执行路径使用节点调度器。
  - 节点消息发送 `send_envelope` 显式接收 `RuntimeContext` 并通过 `ConnectionIo::scheduled` 提交到节点调度器。
- 预算与释放
  - `NodeBudget` 新增连接数与磁盘作业数，新增 `MAX_CONNECTIONS=64`、`MAX_DISK_JOBS=8`；`LoadControl` 提供 RAII `ConnectionPermit`/`DiskJobPermit`。
  - 节点业务连接（`NodeRuntime::accept_one` + `BusinessConnection`）与数据连接（`DataAcceptor` + `DataChannel`）持有连接许可，关闭/失败自动归还。
  - 文件接收 staged digest 阻塞任务持有磁盘作业许可，完成/取消/超时后释放；manifest 预算、Rx/Tx 文件槽位、control/application 队列与 in-flight 并发沿用节点统一预算。
- 调用方
  - 桌面 `ServerState` 持有唯一 `runtime_engine`，运行宿主、文件接收、发送、群组、消息、接力共享同一上下文；移除按请求新建 `LoadControl::new(8)`/`TrafficScheduler`。
  - CLI `send-file`/`receive-file`/`send-group`/`send` 改用 `NodeRuntime`/`RuntimeContext`/`FileTransferService`；接收文件通过节点业务监听与数据接受器。
  - bench、桌面快照与核心文件测试全部迁移到新服务；架构守卫增加无 `ConnectionIo::direct`、无旧组合包装、无 `dispatch_fixed_group_scheduled`、存在 `RuntimeContext`/`DataAcceptor`/`DataRouter` 检查。

## 通过验证

| 命令 | 退出码 | 结果 |
| --- | --- | --- |
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --all-targets --locked --offline` | 0 | 通过 |
| `cargo clippy --workspace --all-targets --locked --offline -- -D warnings` | 0 | 无警告 |
| `cargo test --workspace --locked --offline --no-fail-fast` | 0 | 62 个 test result 全通过，合计 244 passed |
| `openspec validate --all --strict` | 0 | 127 passed，0 failed |
| `git diff --check` | 0 | 无空白错误 |

定向测试：`arc06_runtime` 3 项；`m0_3_transfer_control`、`m0_4_file_timeouts`、`m0_4_transfer_scheduled`、`m0_2_discovery_group` 等迁移测试均通过；桌面 `snapshot` 9 项、`arc04_operations` 2 项、`arc05_inbox` 1 项通过。

## 未测项（NOT_RUN）

- Windows 实机监听、端口释放、文件句柄与线程关闭复验。
- 非 root 用户权限、真实掉电/强制终止恢复。
- 真实双机/多发送端并发与弱网（测试为回环与多任务交错；未做真实双机验收）。
- 高压下磁盘作业预算队列深度分布、文件发送端全量磁盘哈希/提交作业的 disk_job 接入（当前仅接收 digest 阻塞任务接入 disk_job permit；发送端与仓储写入的磁盘预算细化留待后续任务）。
- 真实性能基准（吞吐、内存、延迟 P95/P99）与独立实现验收。

## 回退与下一步

- 回退：恢复 `NodeRuntime` 原独占消费字段与无 data acceptor 实现，恢复 `transfer.rs` 旧直发/组合包装与 `ConnectionIo::direct`、`dispatch_fixed_group` 直发版本，删除 `DataRouter`/`DataAcceptor`、`RuntimeContext` 与连接/磁盘许可，恢复桌面/CLI/bench/测试旧调用；随后重新引入多任务 accept、按请求控制器和预算不统一问题。恢复 `WORK.md` 本卡记录。
- 下一步：按顺序推进 ARC-07 HTTP 与运行时生命周期资源控制。
