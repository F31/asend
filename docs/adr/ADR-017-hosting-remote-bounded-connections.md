# ADR-017 远程托管通道并发连接上限与超限快速拒绝（HOST-56）

- 日期：2026-12-28
- 状态：已采纳（HOST-56 本地安全/资源边界：平台只读远程 ops 与会员取件/协传通道统一限制并发连接数，超限连接在 TLS 握手前快速关闭）
- 范围：`serve_hosting_remote_ops`、`serve_hosting_remote_member` 的并发连接上限；不修改 wire/ALPN/schema/依赖
- 关联：`ADR-011-hosting-cross-machine-contract-proposal.md`、HOST-42、HOST-43、HOST-44、HOST-55、HOST-56

## 问题

HOST-42 评审保留风险包含“无 per-IP/连接级速率限制与证书轮换/撤销演练”。两条远程通道 `serve_hosting_remote_ops` 与 `serve_hosting_remote_member` 此前每次 `accept` 都直接 `tokio::spawn`，慢 TLS 握手/恶意空闲连接可无限占用任务与句柄，缺少有界并发。

## 决定

1. **全局并发连接上限**：kernel config 新增 `HOSTING_REMOTE_MAX_CONNECTIONS = 16`。
2. **TLS 前准入**：两条 serve loop 各自创建 `Arc<Semaphore>`，在 accept 后、TLS 握手/任何请求解析前 `try_acquire_owned`：
   - 获得许可才 `tokio::spawn` 处理连接，许可随任务生命周期持有，连接结束/握手失败自动释放；
   - 无许可时立即 `drop(tcp)`，不分配 TLS/请求资源、不排队等待；客户端得到连接关闭/错误。
3. **保留范围与限制**：
   - 仅为**进程级/通道级并发连接上限**，不是 per-IP 速率限制、不是请求速率限制、不是证书轮换/撤销演练；这些仍 `NOT_RUN`；
   - `DEFAULT_HANDSHAKE_STEP_TIMEOUT` 仍约束握手；连接许可与超时测试均为本地回环真实 TCP/mTLS；真实双机弱网/慢握手/资源耗尽/独立安全审计仍 `NOT_RUN`；
   - 不修改 r2/X101/`Envelope`/ALPN/schema/依赖；远程控制契约仍 `DRAFT_NOT_FROZEN`。

## 验证结果

- 先写失败行为测试 `hosting_remote_ops::remote_ops_bounds_concurrent_connections_and_recovers`（实现前缺 `HOSTING_REMOTE_MAX_CONNECTIONS` 编译失败退出 101，`evidence/HOST-56/red-connection-cap.log`）。
- 实现后：持有上限个数的原始 TCP 连接时，额外连接被服务端快速关闭；释放一个槽位后真实 mTLS `PlatformStatusRead` 成功并返回 `HOSTING_REMOTE_OK`；定向回归/架构/fmt/clippy/openspec/真实双机回归/全量 ci-check 见 `evidence/HOST-56.md`。

## 可逆退出

删除本 ADR、`evidence/HOST-56*` 与 architecture 守卫；移除 `HOSTING_REMOTE_MAX_CONNECTIONS` 常量与两条 serve loop 的 `Semaphore` 准入；还原测试/WORK/计划/评审增补；不触碰历史证据或 `evidence/UI-GUIDE-01/`。
