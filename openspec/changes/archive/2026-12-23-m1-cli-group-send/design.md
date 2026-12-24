## Context
group.rs 已有 dispatch_fixed_group_scheduled；CLI 只需构造带外群配置与发送模板。参考要求固定群各方带外预置，禁止陌生消息自动建群。

## Goals / Non-Goals
**Goals:** 参数解析/成员格式；发送者+成员 FixedGroup 构造；端点键/地址/绑定注册；调度分发与计数输出；node 启用 group_v1；单成员端到端与缺参测试。
**Non-Goals:** 群保存/加载/撤权管理命令、多成员并发端到端、群消息接收展示、文件、配对窗口、UI/双机验收。

## Decisions
1. 成员地址允许 IPv6/端口冒号：先 splitn(4) 取前三域与剩余，再用 rsplit_once(':') 分离 ADDR 与 KEY。
2. 每次命令创建新 scheduler/LoadControl 用于调度器分发；发送前 store 会按 group quota 预留各目标投递。
3. 返回失败目标非空时退出1；离线仅在输出计数，不冒充送达；不输出消息正文。
