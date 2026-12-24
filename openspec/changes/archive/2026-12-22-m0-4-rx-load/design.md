## Context
RxFileSlot 已存在；高层接收需 opt-in 传入共享 LoadControl 与本地 Subject。

## Goals / Non-Goals
**Goals:** 新入口在 D OPEN 前挂接 load，使接收占用 Rx 槽并在通道丢弃时释放；现有入口兼容。
**Non-Goals:** 更改现有默认入口强制挂接、CREDIT/字节窗口、清单全局预算、暂停重入轮、正式基准/双机。

## Decisions
1. `receive_file_transfer_io` 末尾参数 `load: Option<(Arc<LoadControl>, Subject)>`；D accept 成功后立即 attach_load 再 receive_open。
2. 新增 direct/scheduled `_with_load` 入口，默认超时；现有入口传 None。
