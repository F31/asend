## 1. 立项（本卡范围）
- [x] 1.1 建立变更并写明附件24阶段边界、验收表与回退
- [x] 1.2 关联 cases101.csv 门槛与附件25，标注所有实施任务未开始

## 2. 实施（未开始）
- [x] 2.1 设计评审与依赖/许可证/平台影响评估（已形成 design-review.md 内部自审记录；外部评审/真实平台验收仍 NOT_RUN）
- [x] 2.2a 无头节点最小链路（共享骨架、身份目录、信任/撤销持久化、监听、TLS/业务接受、Ping、Envelope收/发/回执/拒绝/去重、等级1/2/3、有限重试、停机排空；由 m1-node-runtime-core/cli/config/identity-dir/listen/accept/cli-accept/bindings-store/session-ping/envelope-receipt/revoke/cli-send-envelope/send-outbound-store/drain/send-retry/envelope-reject/send-delivery-level/send-delivery-one 实施）
- [x] 2.2b1a 配对短核对码体验：核心派生双方一致的 6 位 verify_code；CLI 支持核对后输入 yes，桌面 API/UI 显示核对码并在用户比较一致后确认，保留完整码粘贴路径；见 evidence/m1-pair-short-code-001.md
- [x] 2.2b1 配对码最小流程与业务接入（CLI pair 交换 PairCode 持久化 pending；node 无 --trust 加载 pending 接受并 AGREE 后激活；send 成功；图形/取消/多连接窗口未做）
- [x] 2.2b2a 无头/桌面共用核心会话处理（handle_message 处理 Ping/Pong/Envelope/拒绝/回执；CLI 切为调用核心）
- [x] 2.2b2b-cli-file CLI 文件业务命令：新增 send-file/receive-file 子命令，复用核心 TLS 业务连接、FileManifest/FileManager 与 send_file_transfer/receive_file_transfer（C 协调 + D 数据通道），单文件清单、显式信任端点、接收端 output 保存与最终摘要证据；双进程回环真实 TLS/data 传输测试通过；Windows 实机发送↔WSL 接收真实 OS 文件传输通过（localhost forwarding，20,000字节一致），Windows 桌面新壳静态加载通过；第二台物理机/Windows 接收端/断点续传回归未测
- [x] 2.2b2b1g 旧版 messages.db 迁移：缺失 conversation_id 时补列并用 message_id 回填，再建索引；旧 schema 保留数据回归测试通过；见 evidence/m1-legacy-db-migration-001.md
- [x] 2.2b2b1f 桌面运行时发现文件端到端（本机 Windows）：discover 找到桌面运行时，send-file --discover 自动使用控制端口+1 数据端口，桌面运行时 incoming SAVED/LIST→ARMED→SAVED/字节一致；见 evidence/m1-runtime-discovery-file-e2e-001.md
- [x] 2.2b2b1e 附近设备到文件发送表单：扫描卡片可填入控制地址和控制端口+1 数据地址，提示仍需已信任会话，不自动信任/发送；前端契约测试通过；见 evidence/m1-nearby-desktop-scan-001.md
- [x] 2.2b2b1d 桌面运行时发现响应器：runtime/start 可选 discover_listen，启动 UDP DiscoveryResponder 公布控制端口/别名 asend-desktop；发现模式自动绑定控制端口+1 数据端口（显式不匹配拒绝）；桌面 UI 可配置；快照测试验证 Probe/Response 与负向；见 evidence/m1-runtime-discover-responder-001.md
- [x] 2.2b2b1c 桌面附近设备扫描：核心 browse_once 多候选探测；POST /api/v1/nearby/scan 受令牌/Origin 保护返回 address/alias/instance 且不自动信任；桌面附近设备面板可扫描/展示；回环快照测试通过；见 evidence/m1-nearby-desktop-scan-001.md
- [x] 2.2b2b1b CLI 文件 UDP 发现：receive-file --discover 响应 Probe，discover --addr 列出附近接收端（alias/instance/addr），send-file --discover 自动选择唯一接收端（控制端口+1 数据端口），无/多响应明确失败并列出多候选且发现不自动信任；回环测试与负向通过；见 evidence/m1-nearby-udp-discover-001.md
- [x] 2.2b2b1a CLI 记住已信任设备：成功显式指纹传输后持久化 Active 绑定，后续 `--trust DOMAIN:PEER` 或省略 `--trust`（唯一绑定时）复用，缺省/多端点/未绑定失败；见 evidence/m1-remembered-trust-cli-001.md
- [x] 2.2b2b1 文件业务命令与桌面运行时/共用接口：CLI send-file/receive-file、桌面 `POST /api/v1/files/send`、桌面运行时接收 Offer/D 通道、文件事件/摘要/会话预关联、联系人/草稿/会话模型与安全边界均已落地；WSL↔WSL 双进程与 Windows 发送→WSL 接收通过
- [x] 2.2b2b2 WSL→Windows 桌面运行时文件通道已打通：默认/显式 data_listen 下控制 TLS+D 数据 TLS 均成功，Windows incoming SAVED/事件 LIST→ARMED→SAVED/字节一致；此前裸 TCP 探测占用 listener backlog 的干扰已排除；同宿主镜像 loopback 验证见 evidence/desktop-v0102-windows-reverse-data-001.md（第二台物理设备仍 2.4b NOT_RUN）
- [x] 2.3 负向、恢复与权限/撤权边界测试（已补充非法flags/半身份/损坏bindings与store/端口占用/启动撤销/Envelope拒绝/连接关闭与停机排空边界测试；真实平台与双机仍NOT_RUN）
- [x] 2.4a 本机自动化回归证据（162测试、fmt/check/clippy、OpenSpec strict 114/114；见 evidence/m1-node-runtime-local-regression-001.md）
- [x] 2.4b1j 真实双机文件负向：错误端点指纹被 SPKI mismatch 拒绝，WSL 接收端 HandshakeFailure 且未写入 wrong-fp.txt；见 evidence/m1-node-runtime-real-dual-file-001.md
- [x] 2.4b1i 真实物理跨机反向文件传输（Windows 笔记本 → WSL 192.168.124.5）：CLI send/receive 经 49210/49213 完成，transfer_id/manifest_id/final_digest 两端一致，接收内容逐字节一致；见 evidence/m1-node-runtime-real-dual-file-001.md
- [x] 2.4b1h 真实物理跨机文件传输（WSL→Windows 笔记本 192.168.124.18）：CLI send-file/receive-file 经 49210/49213 完成，transfer_id/manifest_id/final_digest 两端一致；见 evidence/m1-node-runtime-real-dual-file-001.md
- [x] 2.4b1 真实双机基础链路（WSL Linux x64 10.0.0.184 ↔ Windows 11 x64 10.0.0.142，LAN TCP 49210/49211）：交叉编译 Windows exe、双向配对码核验并持久化 Pending 绑定、笔记本 node 监听、本机 CLI send 等级3投递 → result=2 Delivered、对端 envelope duplicate=false count=1 receipt=true；证据见 evidence/m1-node-runtime-real-dual-machine-001.md
- [x] 2.4b1g 真实跨机多成员群发（Windows B + 本机第二节点 C，A CLI send-group 两个成员）：首次 B离线 delivered=1/offline=1；B 启动后重发 delivered=2/offline=0/failed=0，B与C均 accepted/envelope duplicate=false count=2 receipt=true；证据见真实双机证据文件
- [x] 2.4b1f 真实双机撤权拒绝与恢复：Windows node --revoke A 后本机发送收到 TLS HandshakeFailure；撤权持久化，重启不带/带 --trust 均报 endpoint certificate revoked；新数据目录新身份(7ee5...)显式信任 A 后恢复投递 result=2 delivered，对端 accepted/count=1 receipt=true；证据见真实双机证据文件
- [x] 2.4b1e 真实双机断连重试（本机 iptables 对 10.0.0.142:49211 REJECT 2 秒模拟中断；CLI send --retries 10 --retry-delay-ms 1000：attempt1/2 Connection refused、恢复后 attempt3 result=2 delivered；Windows node accepted/envelope duplicate=false count=5 receipt=true；证据见真实双机证据文件）
- [x] 2.4b1d 真实双机群发（本机 CLI send-group → Windows node 49211）：单成员 B、group_v1/durable_receipt/envelope、等级3 → delivered=1/offline=0/failed=0；Windows node accepted/envelope duplicate=false count=3/4 receipt=true；群发路径收后优雅关闭，复验 count=4 后无 TLS close_notify 警告；证据见真实双机证据文件
- [x] 2.4b1c 真实双机反向发送（Windows 11 笔记本 → 本机 WSL）：本机 Windows 防火墙放行 49212 入站、本机 node --listen 0.0.0.0:49212 --trust B 激活绑定、笔记本 CLI send --addr 10.0.0.184:49212 等级3 → result=2 Delivered；本机 node accepted/envelope count=1 receipt=true；证据见真实双机证据文件
- [x] 2.4b1b 真实双机复验与协议关闭修正：发送完成后业务连接发送 TLS close_notify（核心测试+双机第二条消息 accepted count=2、无缺失 close_notify 警告）；CLI/桌面运行时忽略空闲监听 HandshakeTimeout 日志，本机 node 空闲 11s 无 accept failed；证据见 evidence/m1-node-runtime-tls-close-idle-001.md
- [ ] 2.4b ND01/ND02/ND41、既有 r2 真实双机/断电/Windows/独立实现全套回归证据（NOT_RUN；保留原始分母0通过/0失败）

## 3. 验收（未开始）
- [ ] 3.1 双机/故障/容量证据评审通过（按附件25与包外台账）
