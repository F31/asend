## Context
Receive 需要共享 LoadControl 才能实施 Rx 文件槽（4 槽）和清单 2MiB 全局预算；Option 允许绕过。

## Goals / Non-Goals
**Goals:** 默认入口编译期强制提供 LoadControl/Subject；所有 direct/scheduled/timeout/policy 入口挂载一致；失败不消费票据（复用 receive_open）。
**Non-Goals:** 接收 CREDIT/字节窗口接线、按文件大小计费、64MiB 流式清单、正式基准/双机。

## Decisions
1. 在现有参数末尾追加 `load: Arc<LoadControl>, load_target: Subject`；scheduled 已用 `target` 表示业务端点，故挂接目标名用 `load_target`。
2. receive_file_transfer_io 接收 `(Arc<LoadControl>, Subject)` 并直接 attach；删除 `_with_load` 冗余入口。
3. 更新所有测试/基准调用方传共享 LoadControl 与本地接收 Subject；Rx 挂载测试改走默认 `receive_file_transfer`。

## 限制
- 默认入口现在要求调用方显式持有共享 LoadControl；API 不兼容旧调用签名。
- 只覆盖文件接收入口；发送端/群组/响应流不在本卡。
