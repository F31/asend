## 1. 立项（本卡范围）
- [x] 1.1 建立变更并写明范围、参考与放行证据边界
- [x] 1.2 标注实施/真机/真实模型任务未开始

## 2. 原型与验证（未开始）
- [x] 2.1 平台/框架/隐私/依赖评估（已完成 platform-review.md：原生壳+独立FFI桥接+可选推送提示评估；真实构建/真机NOT_RUN）
- [x] 2.2 最小界面或辅助流程原型（Rust MobileInstance 显式生命周期/只读快照辅助流程已落地 m1-mobile-instance；Android/iOS组件与真机未做）
- [x] 2.3-local 本地边界失败/恢复负向测试：损坏 messages.db 返回 Storage 且不覆盖原字节；移除损坏库后返回 NotFound 且不自动建库；有效库关闭/重复关闭/重开与关闭后快照 Closed；证据 evidence/m1-mobile-negative-local-001.md
- [ ] 2.3-platform 权限/撤权/离线/后台恢复负向测试（Android/iOS/FFI 壳与平台模型未实现，NOT_RUN）
- [ ] 2.4 收集真实平台/模型证据；无结果/失败/NOT_RUN 保留原始分母

## 3. 放行（未开始）
- [ ] 3.1 按 D04/D05/附件23 组织联合验收并记录脱敏诊断证据
