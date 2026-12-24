## Context
已有 NodeRuntime 生命周期与 CLI 身份目录；绑定端口是后续 TLS accept/配对流程前置。

## Goals / Non-Goals
**Goals:** --listen 解析；绑定可指定或临时端口；ready 输出实际地址；shutdown 先关闭 listener；绑定失败退出1且不打印 ready。
**Non-Goals:** TCP/TLS accept 循环、配对/业务握手、绑定存储接入、mDNS 公告、连接排空、扩展/公网开关、双机验收。

## Decisions
1. NodeRuntime::listen 使用既有 bind_business_listener/ProviderPolicy::default，不新增依赖；listener 字段私有。
2. shutdown 开始即 `self.listener.take()` 关闭监听，再停采样和加载，确保停机关闭顺序可预期。
3. 测试仅验证内核可连接与关闭后拒连，不声称完成 TLS 或业务服务。
