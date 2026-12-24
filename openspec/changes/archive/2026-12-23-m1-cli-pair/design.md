## Context
核心已有 accept_pairing/connect_pairing、PairingSession、BindingStore；CLI node accept 已能验证 pending/active 绑定并持久化。本卡补最小可验证配对入口。

## Goals / Non-Goals
**Goals:** 监听/连接两模式；PairCode 打印与 stdin 输入；双方 confirm；pending 绑定保存；双子进程端到端测试；参数错误退出2。
**Non-Goals:** 图形确认 UI、超时/取消交互、二维码、自动信任或跳过人工比对、多连接配对窗口、在线撤销/恢复、文件/群组业务、双机真实网络。

## Decisions
1. 配对交换 TTL 120s（now+120s），pending 绑定有效期 300s；会话结束后不自动激活，仍需后续业务 AGREE。
2. 不预设 expected_remote_pin/撤销列表：首次配对依赖 PairCode 人工比对；codes 由 stdin 提供，不落日志文件。
3. 只在 Confirmed 后注册并保存 bindings.json；任何解析/确认/保存失败退出1且不写半成品绑定（已有文件不变）。
4. 与 node accept 共享 data-dir 的 bindings.json，后续 node 启动可加载该 pending 绑定。
