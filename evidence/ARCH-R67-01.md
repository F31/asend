# ARCH-R67-01 架构审视运行记录

2026-12-24，E:\projects\asend，初始 git status --porcelain 为空，HEAD d597267，Rust 1.100.1，Windows。仅审视与建议。读取工程指南、WORK R67、D03 K01/K05 和 workspace 清单。评审文件 evidence/ARCH-R67-01-review.md。

- cargo tree -p asend-core --offline --locked --depth 1 -e normal 退出 0。静态追踪桌面、CLI、移动适配器至 core 的消息、文件、绑定、运行时、数据通道与存储路径。
- 初次误用不存在的 --test storage，测试目标选择失败，随后按实际目标重跑。
- cargo test -p asend-core --locked --offline --no-fail-fast --test architecture --test migration --test read_only_store --test conversation_history --test m0_4_runtime --test m0_4_load --test files_summary -- --test-threads=1 退出 101。18 项，16 通过。files_summary 的 resource_reference_preassociates_conversation_before_offer_and_migrates_old_schema 和 outgoing_saved_record_marks_saved_evidence_and_conversation 分别在 tests/files_summary.rs:151、198 清理目录时遇 Windows 32 文件占用。不能据此判为传输失败或把两项记为通过。可用 cargo test -p asend-core --locked --offline --test files_summary -- --test-threads=1 复查。建议先核对测试所持数据库句柄的关闭顺序。
- NOT_RUN 全量回归、模拟故障注入、跨进程竞争、双机、独立实现、性能基准、体积对比。文档中其余风险来自代码路径推演。没有修改产品、测试、参考资料或分支。
- 回退仅移除 evidence/ARCH-R67-01-review.md、本记录与 WORK.md 的同 ID 追加行。下一最小动作是 A01 的部分迁移旧库失败测试。
