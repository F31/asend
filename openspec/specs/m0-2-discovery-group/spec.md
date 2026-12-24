# m0-2-discovery-group Specification

## Purpose
TBD - created by archiving change m0-2-discovery-group. Update Purpose after archive.
## Requirements
### Requirement: 附近发现报文与候选
系统 MUST 按 P03 编码/解码 ASND 版本 01 的探测与应答，Probe 直接跟随头部不套 Frame，整包 ≤1200 字节；probe_id 与 instance_hint 各 16 字节非零，alias 可选 ≤64 字节，响应 port 必填 1～65535；候选地址取收包源 IP 与应答 port，仅接受 5 秒窗口内匹配 probe_id 的单播应答，缓存 90 秒且相同 alias 不合并。

#### Scenario: 严格报文与 UDP 回环
- **WHEN** 探测/应答经 `probe_once`/`respond_once` 交换或输入畸形头/版本/类型/端口/长度
- **THEN** 合法报文回环得到匹配候选，畸形报文拒绝；不匹配 probe_id 的应答被忽略并超时

#### Scenario: 同名候选与绑定 pin
- **WHEN** 两个发现候选使用相同 alias 但证书端点不同，客户端持有其中之一的绑定 pin
- **THEN** 非绑定端点的候选连接被拒且无投递，绑定端点接收持久消息并返回回执

### Requirement: 固定群逐端分发
固定群 MUST 由带外预置 conversation_id、epoch=1、成员主体与端点 pin 组成；仅成员可发送/接收，消息 MUST 匹配会话、epoch=1、required 含 `group_v1` 且升序；发送只对成员逐端单播并逐端留投递快照与回执；离线或被拒成员单列且不影响其他成员；配额不足 MUST 在写入任何投递前拒绝且无部分预留。

#### Scenario: 配额满额原子拒绝
- **WHEN** 3 个目标、配额为 2 时准备群投递
- **THEN** 返回 `QuotaExceeded`，deliveries 与 messages 计数均为 0；配额为 3 时原子写入 3 条，重试幂等，同键异文 `IdConflict`

#### Scenario: 逐端在线与离线分列
- **WHEN** 群分发包含 2 个在线成员与 1 个不可达成员
- **THEN** 两个在线成员各自提交 1 条收件并推进 DELIVERED，离线成员列入 `offline` 且投递保持 QUEUED，其他成员不受影响

#### Scenario: 陌生发送者与错误目标
- **WHEN** 非成员发送、错误 conversation/epoch、缺 `group_v1` 或 target 非本成员
- **THEN** 接收拒绝且不写入任何消息或回执

