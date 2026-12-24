## Context
已有 NodeRuntime.accept_one、身份目录、监听绑定、BusinessConfig/BindingStore。本卡经 CLI flags 提供最小主体与信任配置并循环接受。

## Goals / Non-Goals
**Goals:** 十六进制主体/信任解析与交叉校验；启动时构造 active 绑定；ready 回显 accept=on/trusted；select 信号/accept；成功打印 peer endpoint 公开值；单端到端 TLS 握手测试。
**Non-Goals:** 配对码流程/动态信任/绑定文件持久化/权限撤销/多对端会话调度/文件与群组命令/连接并发与排空指标/域名配置加密/桌面/双机验收。

## Decisions
1. 绑定由 register_pending(now, now+3600s) 后立即 activate_after_agree(endpoint, now, true) 构造，仅存在于进程内存（本卡未持久化）。
2. 接受模式仅在同时提供 --domain/--peer 时启用；强制 --data-dir 与 --listen，避免无身份或无监听器；--trust 不重复/无上限校验（沿用 BindingStore 语义）。
3. 成功连接仅打印公开 peer endpoint 后丢弃连接；错误打印并继续接受。select 固定 pinned 信号 future，避免漏信号。
