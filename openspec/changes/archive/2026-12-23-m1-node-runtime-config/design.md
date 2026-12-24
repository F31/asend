## Context
无头 CLI 生命周期入口已有；需要最小运行参数面，不引入配置文件解析依赖。

## Goals / Non-Goals
**Goals:** 命令行解析三个数值参数、边界校验、ready 回显、非法退出2、子进程行为测试。
**Non-Goals:** 配置文件/TLS/身份/监听地址/扩展启用/公网与上传开关；真实网络流程/双机验收。

## Decisions
1. 手写顺序解析 `--flag value`，未知参数/缺失值/解析失败/零值都返回错误；不新增依赖。
2. concurrency 上限 100000；sample/shutdown 毫秒数必须 >0 并转换为 Duration。
3. 保持 extensions_enabled/auto_public/contribute_uploads 不可由 CLI 开启（默认 false）。
