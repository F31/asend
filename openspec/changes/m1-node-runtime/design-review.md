# m1-node-runtime 设计评审与依赖/许可证/平台影响评估

- 日期：2026-12-22
- 性质：阶段内设计自审记录（非外部评审；真实平台/双机验收仍 NOT_RUN）
- 范围：无头 node 运行时最小切片（身份目录、信任/撤销、TLS 业务接受、Ping/Envelope、CLI send、停机关闭）

## 1. 评审范围与边界

- 无头 node 与桌面共用 `asend-core` 能力；本阶段只提供 CLI 入口与共享运行时骨架，未引入 UI/桌面依赖。
- 默认 `extensions_enabled=false`、`auto_public=false`、`contribute_uploads=false`，CLI 不提供开启这些行为的入口。
- 不引入外置协调集群/消息队列/专用缓存；节点状态只用本地文件/身份目录和 SQLite。
- 未实现项保持 `NOT_RUN`：真实双机/断电/Windows/NFC/K06/独立实现/M0 复核/系统 mDNS/桌面原型。

## 2. 已实现架构决策

1. **运行时边界**：`NodeRuntime` 管理 LoadControl/TrafficScheduler/采样器/监听器；`accept_one` 委托既有 `accept_business`，不复制 TLS/Hello/AGREE 逻辑。
2. **身份与信任**：`data-dir` 保存 `cert.der`/`key.pk8`（Unix 0600），`bindings.json` 保存信任/撤销状态，`messages.db` 保存消息与投递；损坏文件启动失败且不覆盖。
3. **业务会话**：接受连接后按 peer Hello 取 origin Subject；Envelope 落库去重后回 Receipt，拒绝/过期映射 result=3/4；日志仅公开元数据，不记录正文/密钥/剪贴板。
4. **发送端**：`asend-cli send` 先 `prepare_outbound` 再网络发送；等级1本地 LOCAL_WRITE、等级2 ACCEPTED/result=1、等级3 DELIVERED/result=2；连接失败保留 Queued；有限重试复用固定 Envelope/ID。
5. **停机**：OS 信号通过既有 ShutdownSignalWatcher，node 先关闭监听/通知连接任务退出并在 `shutdown_timeout` 内排空，超时 abort，再保存绑定并退出。

## 3. 依赖与许可证评估

- 直接依赖（asend-core）：blake3、getrandom、rusqlite(bundled)、rcgen、rustls、serde/serde_json、sha2、time、tokio、tokio-rustls、x509-parser；CLI 使用 asend-core 与同版本 tokio；无新增外部依赖。
- `cargo metadata --locked` 统计：109 个包，许可证字段均有声明；主要分布 MIT OR Apache-2.0 / MIT / Apache-2.0 / ISC / BSD-3-Clause / Zlib / CC0 / Unicode-3.0；无强制 GPL 依赖（存在 `MIT OR Apache-2.0 OR LGPL-2.1-or-later` 三选一，可按项目 MIT OR Apache-2.0 选用）。
- `rusqlite` 启用 bundled SQLite：增加编译时间与二进制体积，换取无系统 SQLite 版本差异；SQLite 为公共领域，未新增系统服务依赖。
- 默认特性：rustls/tokio-rustls/rcgen 使用 ring 后端、关闭默认特性；tokio 仅启用 `rt-multi-thread/macros/net/io-util/time/sync/signal`；CLI 无额外 feature。
- 体积/平台影响：bundled SQLite 与 ring 使二进制偏大；未做各平台体积实测（NOT_RUN）。此前里程碑已记录基线，未重跑正式基准。

## 4. 平台影响

- Unix：SIGINT/SIGTERM 映射既有 PlatformExit（143），key 权限 0600 已有测试；mDNS 组播/OS 网卡权限仍为环回/调用方授权，未接系统库。
- Windows：`cfg(windows)` 信号/退出码/句柄与 ACL 未在实机验证；任务 1.4b2b 与 backlog 3.3 保持 NOT_RUN。
- 网络：默认仅绑定显式 `--listen` 地址，不自动公网/UPnP/NAT 穿透；端口冲突启动失败已测试。
- 存储：身份/绑定文件非原子保存、SQLite WAL/FULL 已在 core 实现；断电/介质耐久未验证。

## 5. 安全与信任边界

- 业务 TLS 使用证书 SPKI pin 与 ALPN `asend/1`；只有有效绑定 peer 能通过 Hello/AGREE；启动 `--revoke` 移除绑定并持久化。
- 日志不输出口令、密钥、完整消息或剪贴板；Envelope 仅输出 duplicate/count/receipt 与拒绝结果码；CLI 输出公开 endpoint/message id。
- 未实现配对码 UI/动态信任/在线热撤销；当前信任由 CLI 参数或 bindings.json 预置，属于最小运维路径。

## 6. 评审结论与遗留

- 结论：本阶段最小架构与依赖评估通过内部自审，可继续在现有边界内迭代；不构成阶段验收通过。
- 开放项（后续卡）：配对码流程、文件/群组命令、连接上限/背压/指标、桌面原型、系统 mDNS、Windows 实机、双机/断电验收、ND01/ND02/ND41 与 r2 真实证据。
