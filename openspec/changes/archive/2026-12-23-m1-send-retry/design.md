## Context
send 已在连接前持久化 outbound 并在成功 Receipt 后应用；本卡添加同步有限重试，不引入后台守护/队列扫描。

## Goals / Non-Goals
**Goals:** --retries/--retry-delay-ms 解析与范围；总尝试 N+1；每次重连重发同一 Envelope；失败打印 attempt 计数；最终失败保持 Queued/退出1；成功路径不变。
**Non-Goals:** 后台重试队列/退避策略/抖动/超时分类/Unknown 超时/取消/幂等冲突处理/多收件人/群组/配对流程/双机验收。

## Decisions
1. create connection→send→receive 封装为可重试结果；仅连接/发送/回执失败重试，本地存储打开/prepare/apply 失败不重试直接退出1。
2. 每次重试都新建连接并复用同一 Envelope/固定 ID；绑定 store 保留已有 pending/active 状态。
3. --retries 上限100防止 CLI 长时间阻塞；sleep 仅在还有剩余尝试时执行；attempt 日志不含正文。
