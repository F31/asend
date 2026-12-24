## Context
桌面评估选 Tauri 后置；D03 已预留 asend-desktop。本卡先建独立 crate 的显式辅助流程，验证核心快照接口与脱敏输出，不引入 GUI/网络依赖。

## Goals / Non-Goals
**Goals:** 独立 crate/workspace 成员；显式参数触发；复用核心快照；脱敏元数据；错误退出码与测试。
**Non-Goals:** Tauri/WebView/GUI 布局、动作接口、权限/撤权视图、平台打包/无障碍、真实桌面/双机证据。

## Decisions
1. 不引入 Tauri/前端依赖；二进制仅依赖 asend-core；后续 2.2 GUI 原型再单独评审依赖与体积。
2. 复用 core read_snapshot，CLI/desktop 都不直接格式化存储读取；不输出正文/原始路径。
3. 辅助流程测试不能替代真实平台/桌面/模型证据；2.4/3.1 保持 NOT_RUN。
