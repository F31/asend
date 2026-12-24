## Context
Console 2.1 评估首选本地只读 CLI；MessageStore 已有 counts/sanitized_snapshot 脱敏接口。本卡只做显式触发的诊断辅助流程，不做 UI/远端服务/上传。

## Goals / Non-Goals
**Goals:** console 参数解析；db 缺失明确失败；输出计数与投递元数据（公开id/状态/结果/端点/目标subject）；不输出正文；端到端测试。
**Non-Goals:** UI/图表/Web/移动宿主、服务状态/策略版本/账号代次模型、导出签名/保留清理、权限/撤权视图、SQLite 只读文件锁、上传/远端控制。

## Decisions
1. 不存在 db 时不调用 MessageStore::open，避免创建空库；存在后复用既有检查/读取接口，不新增存储读取路径。
2. 输出仅公开标识与状态，不读取/打印消息正文；state 使用既有 Debug 名，result 无回执显示 none。
3. 本卡仅作为 m1-console-telemetry 2.2 的最小辅助流程原型，不替代桌面/移动宿主/真机证据。
