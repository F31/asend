## 1. 立项（本卡范围）
- [x] 1.1 建立变更并写明范围、参考与放行证据边界
- [x] 1.2 标注实施/真机/真实模型任务未开始

## 2. 原型与验证（未开始）
- [x] 2.1 平台/框架/隐私/依赖评估（已完成 platform-review.md：Tauri2+原生前端+独立crate选型与许可/隐私/平台评估；实际构建与真机NOT_RUN）
- [x] 2.2 最小界面或辅助流程原型（asend-desktop 只读快照辅助流程已落地 m1-desktop-helper；V0.10.2 只读桥接/前端壳切片见 m1-desktop-v0102-loop；真实 Tauri GUI/动作/平台证据未做）
- [x] 2.3 权限、撤权、离线/恢复、边界失败负向测试（已映射/补齐到现有桌面/核心负向测试：认证与 Origin 401/403、成员撤权过期版本、群发/接力未信任/超时/重试、文件发送无信任/缺失路径/缺失会话/操作冲突、草稿/联系人/文件边界；证据 evidence/m1-desktop-prototype-negative-001.md；真实平台/模型 2.4 仍 NOT_RUN）
- [x] 2.4a 收集本地可执行/真实跨 OS 平台证据矩阵：汇总 Windows CLI/Desktop、CLI/桌面文件发送接收、101 消息 Chrome 真实后端种子、CDP 交互/AX/高 DPI 模拟、四视口布局、安全/边界与 console 只读证据；仍不包含 Tauri/系统 WebView/打包证据（见 evidence/m1-desktop-prototype-platform-evidence-001.md）
- [ ] 2.4b 真实桌面宿主（Tauri/系统 WebView）、真实屏幕阅读器、OS 高 DPI、多平台打包与真实模型证据（NOT_RUN）

## 3. 放行（未开始）
- [ ] 3.1 按 D04/D05/附件23 组织联合验收并记录脱敏诊断证据
