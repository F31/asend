## Context

M0.2 以 P03 发现、P05 固定群与 P12 能力 `group_v1` 为输入；当前已有 A03/A04 绑定与业务会话、A05 SQLite 持久收件与回执、A06 双进程恢复。双机环境暂缺，本变更只做本机回环与单元/集成验证。

## Goals / Non-Goals

**Goals:** 发现报文与候选严格边界；同名不误投由绑定 pin 保证；固定群逐端投递、回执、离线单列；配额原子拒绝。

**Non-Goals:** 持续发现/限流预算、mDNS/DNS-SD、群成员存储持久化与撤权、并发调度与重试；M0.3/M0.4；双机验收。

## Decisions

1. Probe 直接编码在 ASND 头后，不套 Frame；编解码严格拒绝重复/未知字段与端口语义不符。
2. 发现候选不携带信任身份，仅表示地址；连接仍走 A04 固定 pin 与绑定主体检查。
3. 固定群名册为内存对象，分发前先 `validate_outgoing_envelope`，存储先做事务内配额检查后写入全部目标或全部不写。
4. 离线/失败分类：网络 `Io`/握手超时归 `offline`，TLS/绑定/回执错误归 `failed`；离线成员投递保持 QUEUED 供后续重试。

## Risks / Trade-offs

- 顺序连接分发可能慢；A04/A07 后改并发队列。
- 群名册未持久化；当前由调用方带外提供，后续按 storage.yaml `group_members` 落地。
- 发现未做限流与接口选择；真实网络需 K03 预算与多网卡试验。

## Migration Plan

无存量破坏；回退删除 discovery/group 与 storage 配额方法、还原 WORK 与勾选。双机验收待环境后另补证据。
