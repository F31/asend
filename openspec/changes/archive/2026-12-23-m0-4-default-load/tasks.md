## 1. 实现
- [x] 1.1 receive_file_transfer_io load 必填并挂载
- [x] 1.2 所有默认 direct/scheduled/timeout/policy 入口要求 load/load_target
- [x] 1.3 移除冗余 `_with_load` 入口并更新调用方

## 2. 验证
- [x] 2.1 默认入口 Rx 槽测试与全量 fmt/check/test/clippy/openspec

## 3. 后续不在此卡
- [x] 3.1 接收 CREDIT/字节窗口、发送端强制 LoadControl、64MiB 流式清单、正式基准/双机
