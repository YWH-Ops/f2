# Tasks

- [x] Task 1: 锁定基线与本批迁移清单
  - [x] 运行 `python tools/layer_audit.py`，记录当前 `exec→game=120`、`exec/arms` 内 50 处引用
  - [x] 按 13 个 arm 文件列出「领域 → flow 模块 → 引用数」映射（conquer/land 14、guild 16、mail/tax/misc 20）
  - [x] 产出验收命令：`cargo build --release`、`cargo test --release`、`python tools/probe_all.py`、`python tools/layer_audit.py --gate`

- [x] Task 2: 迁移出征与地块（14 处）到 `flow::conquer` / `flow::land_info`
  - [x] 把 `exec/arms/conquer.rs` 的事件清扫、敌对判定、特殊地形判定下沉到 `flow::conquer`
  - [x] 把 `exec/arms/land_pick.rs` 的城池面板、资源地定义、归属/守军口径下沉到 `flow::land_info`
  - [x] arm 只保留参数解析与回包/推送；`cmd 6`/`21` 的回包字段与推送顺序不变
  - [x] 验证：`rg "crate::game" src/exec/arms/conquer.rs src/exec/arms/land_pick.rs` 无结果；`probe_arms.py` 对 6/21 实测

- [x] Task 3: 迁移公会指令（16 处）到 `flow::guild_ops`
  - [x] 覆盖 `guild_cmd.rs`（6）、`guild_mark.rs`（9）、`guild_task.rs`（1）
  - [x] 保留 `GuildOutcome` 的 `reply/refresh_attr/push_intros/resync_forts/overview/relations` 语义与 `cmd_id` 差异
  - [x] 保留 `621/623` 共用实现、`622` 删除、`624` 清红点、`625~629` 返回码 `[0]/[-1]/[-2]/[-3]/[-4]`
  - [x] 验证：`rg "crate::game" src/exec/arms/guild_cmd.rs src/exec/arms/guild_mark.rs src/exec/arms/guild_task.rs` 无结果；实测 621/622/624/627

- [x] Task 4: 迁移邮件、税收与其余小臂（20 处）到 `flow::mail` / `flow::tax` / `flow::misc`
  - [x] `mail.rs`（5）→ `flow::mail`，保持 `202/204/208/211` 的 id 解析与已读/领取副作用
  - [x] `tax.rs`（8）→ `flow::tax`，保持 `750/751` 的 CD、次数上限与 `90005` 推送
  - [x] `task/profile/progress/rank/ai_host/exercise`（7）→ `flow::misc`，保持 `400/501/502/871/872/700/1001/821~827` 行为
  - [x] 验证：`rg "crate::game" src/exec/arms` 输出 0 条

- [x] Task 5: 收紧审计闸门并更新文档
  - [x] 在 `tools/layer_audit.py` 增加 `exec/arms` 硬规则：该目录出现 `crate::game` 直接判红并打印文件:行号
  - [x] 更新 `tools/layer_audit_baseline.json`：总量 ≤ 314、`exec→game` ≤ 70；`exec→flow` 增量注明为预期
  - [x] 在 `ARCH_LAYERS.md` 增加 S48 记录（迁移清单、计数变化、硬规则）
  - [x] 清理迁移后未使用的 import；`cargo build --release` 0 warning

- [x] Task 6: 全量回归与差异审查
  - [x] `cargo test --release` → 110 passed / 0 failed
  - [x] `python tools/probe_all.py` → 14 条全绿、exit=0
  - [x] `python tools/layer_audit.py --gate` → GREEN，`exec/arms` 硬规则通过
  - [x] `git diff --stat` 只包含 `src/exec/arms`、`src/flow`、`tools/layer_audit*`、`ARCH_LAYERS.md`；`data/` 无改动

# Task Dependencies

- Task 2、3、4 依赖 Task 1，可并行推进
- Task 5 依赖 Task 2、3、4 全部完成
- Task 6 依赖 Task 5
