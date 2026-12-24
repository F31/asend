## Context
参考禁止应用与系统同时注册同实例；完整 mDNS 探测/冲突解决需系统库。本卡实现应用层简单冲突检测：查询服务后检查已知响应候选。

## Goals / Non-Goals
**Goals:** 冲突候选检测；拒绝注册不发送自身公告；不同标签可注册；校验接口/重复注册先于探测。
**Non-Goals:** 系统 Bonjour 库/OS 权限 API/完整 RFC 6762 探测延迟与重命名/真实 5353 组播冲突/多地址族。

## Decisions
1. conflict_check 发送服务 PTR 查询、等待 timeout 读取响应并解析候选；同 instance_label 且 port 或 address 不同于自身则返回 true。
2. register_with_conflict_check 先广告校验/接口校验/已在注册表重复检查，再 conflict_check，冲突返回 Conflict；否则调用 register。
3. 测试利用环回 socket 中已排队公告模拟冲突响应，不依赖守护线程或真实 5353。
