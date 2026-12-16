# 十层架构落地方案（stardust-mock）

> 目标：把现有单体（`logic.rs` 8.4k 行 + 31 个平铺模块）按十层收口成**有边界、单向依赖**的模块树。
> 约束：**不改协议、不改存档格式、不破坏 76 个既有测试**；每一步都能单独回退；每步验收 = `cargo test --release` 全绿 + 一次实机登录回归。

## 1. 目标模块树

```
src/
├── main.rs            # 只做装配：读配置 → 起网关 → 起管理端
├── config.rs          # 配置（第 2 层：加载）
├── data/              # ① 数据层 ✅
│   ├── atomic.rs      #   原子落盘（临时文件 + fsync + rename）
│   └── chars.rs       #   characters.txt 读写（加锁 RMW）
├── load/              # ② 加载层 ✅
│   ├── registry.rs    #   区服注册表 servers.txt（旧 6 列格式兼容）
│   └── tables.rs      #   静态表（hero_skill 等，OnceLock）—— 待迁
├── exec/              # ③ 原子执行层 ◐（原语已迁，分发表待拆）
│   ├── json.rs        #   JSON 参数原语（元素扫描/转义/账号解析/征兵请求）
│   └── dispatch.rs    #   cmd_id → 处理器（现为 logic.rs:3306 的巨型 match）
├── flow/              # ④ 组合层
│   ├── guild_op.rs    #   工会作战任务状态机
│   ├── fort.rs        #   要塞建造/升级
│   └── march.rs       #   行军/RTT 编排
├── game/              # ⑤ 玩法层
│   ├── world.rs  battle.rs  task.rs  hero.rs  shop.rs  mail.rs  chat.rs
├── perm/              # ⑥ 权限层（待拆）
│   └── roles.rs       #   管理端角色/游戏内 @OP 权限
├── session/           # ⑦ 会话层 ✅
│   └── mod.rs         #   Session（在线上报/配对回收，Drop 兜底）
├── auth/              # ⑧ 鉴权层 ✅
│   └── policy.rs      #   登录准入（AI 号/封禁）+ 管理端注册门
└── gateway/           # ⑨ 网关 ✅
    ├── tcp.rs         #   游戏 TCP 监听/accept（已完成）
    ├── http.rs        #   登录 8090 / 更新 8800
    └── admin_http.rs  #   管理端 8091
                     # ⑩ 侧支 P2P —— 本项目不存在，保持 N/A
```

## 2. 依赖方向（只允许向下）

```
gateway → exec → flow → game → data
   ↓        ↓      ↓       ↓
session/perm/auth ──────────┘
load ──→ data
```

- 上层可调下层，**下层不允许 `use` 上层**；
- `data` 以外任何模块禁止出现 `fs::write`（存档只能走 `data::atomic`）；
- 协议编解码只在 `exec::wire_in` 与 `gateway` 出现，玩法层只收发已解析的结构。

## 3. 迁移顺序与验收

| 步骤 | 内容 | 风险 | 验收 |
|---|---|---|---|
| **S1 ✅** | 抽 `data` 层：`store.rs` → `data::chars`，落盘换 `data::atomic`（临时文件+fsync+rename）；新增 4 个单测 | 低 | 80 测试全绿 |
| **S2 ✅** | 抽 `gateway::tcp`：`bind_game` / `serve` 移出 logic，`logic::handle` → `pub(crate) handle_conn`；logic 保留 `pub use` 别名 | 低 | 80 测试全绿 |
| S3 ✅ | 抽 `session::Session`：`ConnStat` 移出 logic（`pub(crate)` 开着的在线登记守卫，`Drop` 配对回收），logic 只留别名 | 低 | 80 测试全绿 |
| S4 ✅ | 抽 `auth::policy`：登录准入（AI 号/封禁）+ 管理端注册门收敛成纯函数；**补上封禁拦截**（原来只记录不拦） | 中 | 87 测试全绿 + 启动冒烟 |
| S5 ✅ | 抽 `load::registry`：`ServerRow`/`servers.txt` 读写从 admin 迁出，落盘改原子写 | 低 | 87 测试全绿 + 启动冒烟 |
| S6a ✅ | 抽 `exec::json`：`json_elem_at/string_at/int_at`、`escape/unescape`、`parse_account`、`json_conscript_reqs` 迁出 logic；顺手修掉征兵请求「只解析第一对」的截断 bug | 低 | 91 测试全绿 |
| S6b ✅ | 拆 `exec::dispatch`：2,207 行分发表整块迁出 `logic.rs`（`ConnStat`→`Session`，29 个 helper + 2 个常量 + 3 个 `Shared` 方法开 `pub(crate)`） | 高 | 93 测试全绿 + 协议探针实测登录/CGConnect |
| S7 ✅ | 抽 `perm::roles`：公会职位判定收敛（插旗 1/2/5、审批与治理 1/2），替换 `guild_mark` 与 `guild.rs` 里 6 处内联 `matches!` / `position == 1 \|\| == 2` | 低 | 93 测试全绿 |
| S8 ✅ | 网关收口：`http.rs`→`gateway/http.rs`、`admin.rs`→`gateway/admin_http.rs`（`admin.html` 一并搬，`include_str!` 才不断），全仓 `crate::http::`/`crate::admin::` 15+2 处改写 | 中 | 93 测试全绿 + 后台 37KB 页面 200 |
| S9 ✅ | 玩法/组合层归位：`flow/`(4 个作战编排) + `game/`(17 个玩法系统)，21 个文件迁移、~470 处 `crate::X::` 改路径、9 处 `include_*!("../data/")` 改 `../../data/` | 中 | 93 测试全绿 + 协议探针通 |
| S10 ✅ | 拆 `logic.rs`：`logic/user.rs`（角色存档模型与读写，2,276 行）+ `logic/mod.rs`（连接循环/在线表/推送，3,907 行），模块对外的 `crate::logic::UserCtx` 路径不变 | 高 | 93 测试全绿 + 协议探针通 |
| S11 ✅ | 抽 `exec::reply`：1,970 行「状态 → JSON/表行」渲染（2008 世界视图、90005 行、登录包、要塞/小地图/视野矩形）从 logic 迁出，`logic/mod.rs` 3,907 → **1,939 行** | 中 | 93 测试全绿 + 协议探针通 |
| S12 ✅ | 收尾清空根目录：`pb`/`wire`/`cmds` → `exec/`，`gamedata` → `load/tables`，`config` → `load/config`，`store` 兼容壳 → `data/store`；`src/` 只剩 `main.rs` | 中 | 93 测试全绿 + 协议探针通 |
| S13 ✅ | 权限层补漏：公会 `128` 改公告、`123` 撤职、`139/140/141/145` 编组、`108` 解散原来**任何成员都能按**，统一加 `may_manage_guild` 校验；`109` 退会与 `124` 放弃官职保持自由 | 中 | 94 测试全绿（新增权限回归用例） |
| S14 ✅ | 真正实现 `108` 解散：`GuildStore::dissolve()` 删公会本体 + 成员绑定 + 申请 + 双向外交关系，并清 `guild_groups.txt` / `guild_marks.txt` / 公会编号；`perm::roles::may_dissolve_guild` 只放会长 | 中 | 96 测试全绿（新增 `chairman_dissolve_cleans_side_files`） |
| S15 ✅ | 复活 `game/xianxia.rs`（631 行，修仙版战斗模拟）：`load/tables` 补 `XHero`/`XSkill` 类型 + `data/xianxia.txt` 的 `xhero`/`xskill` 解析 + `GameData::x_hero/x_skill`，`game/mod.rs` 恢复 `pub mod xianxia;` | 中 | 102 测试全绿（xianxia 自带 5 个用例 + 新增表加载断言） |
| S16 ✅ | 玩法层战斗收口：新增 `game/combat.rs` 唯一战斗入口，按 `--battle-engine classic\|xianxia` 选引擎（默认 classic）；`user.rs`×2、`world.rs`×2、`exercise.rs`×1 五处 `battle::simulate` 全部改走 `combat::simulate` | 中 | 105 测试全绿（新增双引擎同契约用例），两引擎各起一次服 + 协议探针通 |
| S17 ✅ | 双引擎战报对比工具 `--compare-battle`（真实英雄表造 3v3，同 seed 跑两套引擎落盘 `battle_compare.txt`），并用它揪出修掉修仙引擎 3 个真实缺陷：伤害未按剩余兵力封顶（`#3d` 写出 9000/3000 兵）、群攻伤害被算进单卡 `#3d`、`0l`/`1r` 用非技能 id（1..7）冒充技能 id | 中 | 108 测试全绿（含 320 场×2 引擎扫盘 + `3d` 不越界断言） |
| S18 ✅ | 拆 `logic/mod.rs`（1,939 行）：`shared.rs` 376（`RuntimeStats`/`Shared`/`FieldArmy`/默认都城）、`conn.rs` 571（`handle_conn`/`march_tick`/`send`/日志/网关别名）、`recruit.rs` 174（抽卡权重/卡池/发英雄/事件奖励）、`replies.rs` 114（邮件详情/引导开关/默认回复/聊天回显）；`mod.rs` 剩 760 行，只留常量 + 体力规则 + 判定 + 测试 | 高 | 108 测试全绿 + 起服四口在听 + 协议探针通 |
| S20 ✅ | 后台补齐 AI 接口：`GET /api/ai/hosts` / `POST /api/ai/host`（开关托管，`on` 省略=反转）/ `POST /api/ai/nudge`；`ai::kick` 改名 `nudge_now`（它只把 `next_tick` 归零，不删数据，「托管中不能踢」的守卫是误读，已删） | 中 | 108 测试全绿，三条接口 curl 实测通过，警告 49→47 |
| S21 ✅ | 后台前端：AI 页新增「代管真实账号」卡片（托管账号是真实账号，不在 `ai_*` 列表里，老 UI 根本看不见）；`loadAiHosts()` 拉名单，徽标 + `×` 关闭，输入框开启 | 中 | 108 测试全绿，`on:1/on:0/省略反转` 三种入参实测，`ai_host.txt` 无脏数据 |
| S22 ✅ | 拆 `game/guild.rs`（2,596 行）→ `game/guild/`：`json.rs` 615（写类 cmd 回包）、`members.rs` 589（官员/成员/编号/领地/同步/测试）、`proto.rs` 412（PB 编码器 + 读类回包）、`store.rs` 375（`GuildStore` + 落盘）、`mod.rs` 313（类型 + 工具 + 再导出）、`rank.rs` 218（cmd 700 三榜）、`relations.rs` 127（631/632/2131） | 中 | 108 测试全绿（6 个公会测试随 `members.rs` 走）、起服四口在听、探针通、警告保持 47 |
| S23 ✅ | 拆 `logic/user.rs`（2,276 行）→ `logic/user/`：`city.rs` 668（城建/资源地/征兵/结算 `impl UserCtx`）、`archive.rs` 503（`new`/`load`/`save`/`row`）、`battle.rs` 358（战报读写/PVP/战斗卡）、`mod.rs` 324（`Hero`/`UserCtx`/`BattleRecord`/`MarchState` 等类型 + 再导出）、`files.rs` 187（建造队列/建筑/要塞部队读写）、`born.rs` 174（出生/新手保护/钻石）、`rules.rs` 108（建造时长 + 英雄血量公式） | 中 | 108 测试全绿、起服四口在听、探针通、警告保持 47 |
| S24 ✅ | 拆 `exec/reply.rs`（1,991 行，全是顶层函数）→ `exec/reply/`：`map.rs` 512（2008 世界视图/小地图/要塞行/行指纹）、`shell.rs` 484（推送表/出生点/建筑行/模板替换）、`world.rs` 296（世界广播与城/地/雾/部队行）、`push.rs` 199（主动推送 + 视口落盘）、`report.rs` 157（战报行与战报体）、`user.rs` 131（`pb_user`/登录包）、`packet.rs` 123（`reply_pb`/请求体解析）、`init.rs` 66（登录初始化 JSON）、`power.rs` 41（势力值表 + `forces_power`）、`mod.rs` 48 | 中 | 108 测试全绿、起服四口在听、探针通、警告 47→**45** |
| S25 ✅ | 清 dead_code：删 8 个「已有等价实现」的重复函数（`city_elem`/`land_elem`/`official_rows_json`/`relation_guilds_json`/`mail_detail_reply`/`esc`(fort)/`base36`/`engine_name`，后两个有测试钉协议，改为加 `#[allow(dead_code)]` 保留）；13 个「cmd 还没接」的协议面加 `#[allow(dead_code)]` + 原因；8 个结构体的「解析保留字段」整体放行；真问题顺手修 4 处：`guild/json.rs` 里 `105 \| 107` 被前面分支遮蔽（unreachable）、`ai/guild.rs::world_changed` 赋值后立刻 `return true`（冗余，变量始终为 false，直接删）、`ai/act.rs` 两处未用 `id` 与多余 `mut`、`mail.rs` 未用 `dir` | 中 | `cargo build --release` **0 error / 0 warning**；108 测试全绿；服务端重启后四口在听、探针通 |
| S26 ✅ | 巨型 `match` 开切口（两段）：① 抽 3 组「不依赖跨分支标志」的臂到 `exec/arms/`——`retreat.rs`（62/63/64 撤回，返回 `(reply, refresh)` 取代直接写 `refresh_attr`）、`minimap.rs`（261/262/263）、`rank.rs`（700）；② 把剩下 5 个跨分支标志 + `refresh_attr` 收进 `CmdCtx` 结构体（`#[derive(Default)]`，6 字段各带原注释），函数体内 38 处引用改成 `cx.*`，为后续整组搬臂铺路 | 中 | `cargo build --release` **0 warning**；108 测试全绿（14 连跑复验）；`probe_arms.py` 实测 261=`{"1030874":9}`、262=163B、263=81B、700=1,523B、62=`{"result":1}`；`probe_dispatch.py` 仍 `403 body=70B` + `GCJsonCmd: 14` |
| S27 ✅ | 搬 cmd 6（CONQUER_FIELD_CMD，159 行）→ `exec/arms/conquer.rs`，`CmdCtx` 从 `dispatch.rs` 挪到 `exec/ctx.rs` 开 `pub(crate)`，臂变成 `6 => conquer_field(user, cfg, peer, &text, &mut cx)`；顺手修一个真 bug：cmd 6 **没落地**时（同槽在途 / wid≤0 / 非敌对他人地 / 特殊地形）会走 `pushes_for(6)` 把夹具里的 `{target_wid}`/`{land_name}`/`{protect_end}` 占位符原样推给客户端（日志可直接看到 `"wid":{target_wid}`），现在这条不再发，只重推 2008 | 中 | `cargo build --release` **0 warning**；108 测试全绿；实测「落地」→ 回 `{"result":1}` + 建行军 + 90005 属性刷新，「同槽在途」→ 回 `{"result":1}` 且只推 2008、日志零占位符；`dispatch.rs` 2197 → **2023** |
| S28 ✅ | 继续搬 5 条臂：`56\|307` 开始放弃 + `308` 取消 → `exec/arms/land_drop.rs`（`start`/`cancel`，状态经 `cx.drop_started` 回写）；`621\|623` 公会标记增改 + `622` 删除 + `624` 清红点 → `exec/arms/guild_mark.rs`（`add_or_edit`/`delete`/`clear_notify`，带 `cmd_id` 与 `&Shared` 参数） | 中 | `cargo build --release` **0 warning**；108 测试全绿；实测：`56`→`{"result":1}`+2008+90005、`308` 同、`624`→`[0]`+90005、`621`→`[0]`+2121（mark id=2）、`622`→`[0]`+2122；`dispatch.rs` 2023 → **1771** |
| S29 ✅ | 结构化作戦任务五条 `625~629`（167 行）→ `exec/arms/guild_task.rs`（`detail`/`join_or_leave`/`list`/`cancel`/`bind`，154 行）。629 原来的 `(|| -> String {...})()` 闭包改用裸 `return` 早退，返回码语义不变（`[0]`/`[-1]`/`[-2]`/`[-3]`/`[-4]`） | 低 | `cargo build --release` **0 warning**；108 测试全绿；实测 `627` 列表 6 条 6,076B、`625` 详情 #1 873B、四条 not-found 全部 `[-1]`；`dispatch.rs` 1771 → **1611** |
| S30 ✅ | 部队编成三条 `30` 上阵 / `31` 下阵 / `32` 拖拽换位（267 行）→ `exec/arms/army.rs`（`add_hero`/`remove_hero`/`switch_hero`，290 行，含抽出的 `fort_of()` 判要塞归属）。三条伪装的「主城编队 vs 要塞驻军」双存储分支、以及 `[cityWid, armyIdB, posB, armyIdA, posA]` 的参数错位历史注释全部保留 | 中 | `cargo build --release` **0 warning**；108 测试全绿；实测：`30` 无效英雄→`{"result":0}`、`31` 无效→`{"result":0}`、`32` 非法队伍→`{"result":0}`（日志 `army_max=2 pos_front=1`）、`32` 合法换位→`{"result":1}`（日志 `switch heroes army 2 pos 1 <-> army 1 pos 2 (slot 21<->12) heroes Some(1)<->Some(46)`）；`dispatch.rs` 1611 → **1348** |

| S31 ✅ | 三条臂：`21` 地块面板（62 行）→ `exec/arms/land_pick.rs`（`field_info`，76 行，含城池口径 / 他人地块反查归属 / 耐久口径三处注释）；`750\|751` 内政税收 → `exec/arms/tax.rs`（`revenue`，92 行，**必须多带 `s: &mut TcpStream`**——改完要自己推 90005 `Tb_user_revenue`，返回 `io::Result<String>`，臂里用 `?`）；`91` 战报一键已读 → `exec/arms/battle_read.rs`（`mark_all_read`，22 行） | 低 | `cargo build --release` **0 warning**；108 测试全绿；实测见 4. 当前进度 S31 条；`dispatch.rs` 1348 → **1211** |

| S32 ✅ | 城建三件套：`13\|14\|15` 建造/升级/降级 → `exec/arms/build.rs::upsert`，`16` 取消 → `cancel`，`19` 立即完成 → `finish_now`；三条统一返回 `(String, bool)`，第二值即原 `cx.refresh_attr = true`。`build_id_u = cityWid*100+buildId` 的三路入参兼容与「先入队再下发 state=1+end_time」的注释整段保留 | 低 | `cargo build --release` **0 warning**；108 测试全绿（13 连跑）；实测：`14 [1480917,10]`→`{"result":1}` 日志 `build 10 queued 6 -> 7 state=1 (90s)`、队列占用再发→`{"result":0}` 日志 `busy=true`、`16`→`{"result":1}`、`14 [148091710]`→`{"result":1}`、`19`→`{"result":1}`、`15`→`{"result":1}` 日志 `queued 7 -> 6 state=2 (100s)`；`dispatch.rs` 1211 → **1162** |

| S33 ✅ | `33\|37` 开始征兵 → `exec/arms/conscript.rs::start`（含「客户端从不发 504 phase 10，所以用征兵把 guide 从 9 推到 10」的补丁），`35` 取消 → `cancel`。顺手清掉 `logic/replies.rs` 里对 `json_conscript_reqs` 的 `pub(crate) use` 再导出（模块改为直接从 `exec::json` 取，旧再导出变成 unused import） | 低 | `cargo build --release` **0 warning**；108 测试全绿（服务停掉 2 连跑 + 服务在跑 12 连跑）；实测：`33 []`→`{"result":0}` 日志 `need=[9600,4000,10400,0] have=[2600,4000,2400,5000]`（资源不足，正确拒绝）、`37 [1,[[1,10]]]`→`{"result":1}` 日志 `conscript 1 heroes +10 soldiers cost=[120,50,130,0]`、`35`→`{"result":0}` 日志 `conscription finished -> heroes refilled`（冷却已过）；`dispatch.rs` 1162 → **1127** |

| S34 ✅ | `202` 收件箱 / `204` 已读+详情 / `208` 领取附件 / `211` 全读 → `exec/arms/mail.rs`（`inbox`/`read`/`claim`/`all_read`），`22` GET_NPC_RECRUIT_INFO 并入 `land_pick.rs::militia`（与 21 同一套「主城/自己的地 = 0 守军」口径）。**顺手修一个真 bug**：`204`/`208` 的 id 解析只 `trim_start_matches('[')`、没去收尾 `]`，`[1]` 解析成 `"1]"` → `parse` 失败 → 恒为 0，领取永远作用在 0 号邮件 | 低 | `cargo build --release` **0 warning**；108 测试全绿；实测修复前 `mail read id=0` / `mail claim id=0 -> [0]`，修复后 `mail read id=1`、`mail claim id=1 -> [1]`，`204 [1]` 回 `[1,"","","","",0,0]`、`202` 收件箱首封 read 标志 0→1；`22 [60379]`→`[600]`、`22 [1230893]`→`[5000]`；`dispatch.rs` 1127 → **1092** |

| S35 ✅ | `10` 战报列表心跳 → `exec/arms/report.rs::list`（**只在已读数真变化时才落盘**的铁律整段保留），`11` 单条详情 → `detail`，`504` 引导 checkpoint → `exec/arms/guide.rs::record`（只前进不后退）。顺手把 `arms/mod.rs` 统一成「全路径调用的模块一律 `pub(crate) mod`」，删掉别名再导出 | 低 | `cargo build --release` **0 warning**；108 测试全绿；实测 `10`→ json=2B / **pb=40,451B**（`BattleReportProfileList` 真下发）、`11 [1]`→ json=2B / pb=329B、`504 [5]`→ 12B 且日志 `guide record raw=5 -> stored 15`（已满级不回退）、`504 [2]`→ `raw=2 -> stored 15`；`dispatch.rs` 1092 → **1059** |

| S36 ✅ | 前线要塞 `53` 建造 / `54` 拆除 / `55` 取消建造 → `exec/arms/fort.rs`（`build`/`remove`/`cancel`，带 `&Config` + `&Shared`，内部 `broadcast_world`）。`FORT_COST=[8000,10000,8000,8000]`、`owns` 判定、「名字由服务端生成、忽略客户端自由文本」三处注释整段迁移 | 中 | `cargo build --release` **0 warning**；108 测试全绿（15 连跑，flake 已根治，见下）；实测三条拒绝路径：`53 [1480920,2,..]`→`[-1]` 日志 `rejected: res_not_enough`、`54 [1480920]`→`[-1]` 日志 `remove ... not-found`、`55`→`[-1]` 日志 `cancel ... not-found`；成功路径需 8000+ 四资源，本轮未构造（见风险）；`dispatch.rs` 1059 → **991** |

| S37 ✅ | 故意空转的命令收成 `exec/arms/noop.rs`：`OK = {"result":1}` / `EMPTY_OBJ = {}` 两个常量 + 两份**文档用**索引表（`RESULT_ONLY=[552,85,87,610]`、`UNION_EMPTY=[100,103,104,111,112,121,136,148]`，带 `#[allow(dead_code)]`）。这一片的收益不是行数，是让「这些 cmd 为什么什么都不做」有一个可检索的落点 | 极低 | `cargo build --release` **0 warning**；108 测试全绿；实测 `552/85/610`→`{"result":1}`、`100/148/135`→`{}`；`dispatch.rs` 991 → **992**（多一行注释） |

| S38 ✅ | `501` 设置个人介绍 → `exec/arms/profile.rs::set_intro`（写 `guild_number::set_base`，编组编号与自定义原文同一字段，所以必须 `refresh_attr`）、`502` 读资料 → `get`；`871` 天下大势状态 → `exec/arms/progress.rs::info`、`872` 领奖励 → `reward`（四种资源各 +200，刻意不做红点） | 低 | `cargo build --release` **0 warning**；108 测试全绿；实测 `501 ["探针写的一句介绍"]`→`[1]`、`502 [10001]`→`[1]`、`871 []`→ 132B 状态行 `{"id":10013,"progress_id":13,"region":10,...}`、`872 [1,0]`→`[1,100]` 日志 `progress reward id=1 res=[3480,4950,3270,6000]`；`dispatch.rs` 992 → **982** |

| S39 ✅ | 训练/演武 `821..=827` → `exec/arms/exercise.rs`。**接口改了**：臂内原本自己 `send` 两次 90005，现在返回 `(String, Vec<Packet>)`，由 dispatch 逐个 `send(s, peer, p)?`——走同一个 `logic::send`，`<- TX` 日志与字节序完全不变，但推送条数变成可断言的东西 | 中 | `cargo build --release` **0 warning**；108 测试全绿；实测 `824 [1]`→`{"result":1}`+90005、`825 [1480920]`→同、`826 [1,0]`→`[0,[0]]`、`827 []`→`[1,[1000193]]`（真打一场并生成战报 id）+90005、`821 [1,1]`→`{"result":1}`+90005；日志 `exercise cmd=827 reply=[1,[1000193]] push=true`；`dispatch.rs` 979 → **961** |

| S40 ✅ | 公会指令族 31 条（`102\|101\|106\|108\|109\|128\|180\|114\|120\|110\|632\|631\|105\|107\|113\|116\|117\|122~126\|129\|139~147`）→ `exec/arms/guild_cmd.rs`。4 个后处理钩子从臂里的 5 个 `if` 收成 `GuildOutcome{ reply, refresh_attr, push_intros, resync_forts, overview, relations }`，2131 广播抽成 `queue_relations`。`starts_with("[1")` 判定原样保留 | 高 | `cargo build --release` **0 warning**；108 测试全绿；实测 `128`→`[1]`、`139 [1,[[1,1]]]`→`[1]` + 90005（`refresh_attr` 钩子生效）、`101 [100]`→`[-1]`（无 101 成功钩子，负向验证）、`631 []`→`[-1]`（无 2131 队列，负向验证）、`114`→`[1]`；`dispatch.rs` 961 → **935** |

| S41 ✅ | `3` 改名 → `exec/arms/character.rs::rename`、`2` 创建角色 → `create`（清 lands/deploys/heroes/skills/tasks_done + `seed_base_skills` + 重置 `born`，**不清 name** 的注释整段保留）；`641` 建立势力 → `exec/arms/nation.rs::establish`（返回 `(String, bool)` 表达原 `cx.nation_new`） | 中 | `cargo build --release` **0 warning**；108 测试全绿；实测（`rtest3`，不用 10001）：`3 ["观察者3"]`→`{"result":0}` 且随后 `2` 的日志 `created character user_id=320003 name="观察者3" region=1 city=666,624`（改名真生效）、`2 []`→`[1,[["Tb_user_stuff",…]]]` 全量 gameInfo；`10001` 发 `641`→`{"result":0}` 日志 `NATION_ESTABLISH grid=8/9 nation=false rejected=true`；`dispatch.rs` 935 → **878** |

| S42 ✅ | `301` 抽卡 → `exec/arms/recruit.rs::draw`（保 `[700101,[[0,heroId,0],…],0]` 已验形状、`CARD_BAG_MAX` 上限、guide 推到 2/6/12）；`400` 任务奖励 → `exec/arms/task.rs::award`（**失败回 `[0]` 不能回空串**的注释保留）；`1001` AI 托管 → `exec/arms/ai_host.rs::toggle`（`[true]/[1]/[0]` 三种写法兼容） | 中 | `cargo build --release` **0 warning**；108 测试全绿；实测 `301 [1,1,0]`→`[700101,[[0,100516,0]],0]`+90005、`301 [1,1,1]`→五连 `[[0,100141,0],[0,100579,0],…]`、`400 [1]`→`[0]`（未达标，无 90005）、`1001 [true]`→`[1]`、`1001 [false]`→`[0]`；日志 `recruit -> hero uid=110 id=100349`、`task award task=1 rejected`、`ai host 10001 -> true (handle_ready=true)`；`dispatch.rs` 878 → **810** |

| S43 ✅ | 兜底臂 `_` → `exec/arms/fallback.rs::handle`：武将/技能指令（70-77、80-83、611/612）先问 `cmds::hero_skill_cmd`，不认识再落 `replies_for` 通用夹具。搬完 `match` 里**没有任何内联业务块**了 | 低 | `cargo build --release` **0 warning**；108 测试全绿；实测 `70`/`611`/`199`/`999` 全部回 `{"result":0}`（非空回包，不会触发重发）；`dispatch.rs` 810 → **804** |

| S44 ✅ | `reply` 之后的 367 行回包/推送骨架（`substitute`→`reply_pb`→发 `GCJsonCmd`→`chat_echo`→`nation_new`→`conquer`/`pushes_for`→放弃到期/放弃开始→心跳全表重推→`reload_from_disk`→`build_finished`→`refresh_attr`→`event_changed`）整段搬到 `exec/deliver.rs::deliver()`，14 个阶段的**顺序一行没改**，只把 `build_finished` / `dropped_due` / `cx` / `cmd` / `text` 参数化 | 中 | `cargo build --release` **0 error / 0 warning**；108 测试全绿；实测 `501`→`[1]`+90005、`262`→163B+2008(7,440B)+90005(10,181B)、`10`→`{}`（pb 通道）、`100`→`{}`+2008+90005、`90003`→`{"result":0}`+90005(14,094B)+2008；日志可见 `tasks 167 rows`/`cities 1 rows`/`forts 12 world_city + 12 build rows` 全部照旧；`dispatch.rs` 804 → **449**，`deliver.rs` **410 行** |

| S45 ✅ | 收尾验收：① `src/testutil.rs` + 21 处测试临时目录改带 nonce（`sd_<tag>_<pid>_<纳秒>_<序号>`），根治 pid 复用型的测试抖动；② `tools/probe_all.py` 做成回归闸门（14 条只读命令 + 退出码）；③ 测试构建的 7 条 warning 清零；④ 文档与目录树对齐磁盘 | 低 | `cargo build --release` **0 warning**；`cargo test --release` **0 warning / 108 passed**；`probe_all.py` 输出 `GREEN: 14 条全绿`、`exit=0`；工程 **114 个 .rs / 31,006 行**；`dispatch.rs` **449 行**（原 2,228，累计 −79.8%） |

## 4. 当前进度

- **S1 完成**：`src/data/{mod,atomic,chars}.rs`；`src/store.rs` 变 8 行兼容 shim；`characters.txt` 由截断直写改为原子替换（断电不再留半截存档）。
- **S2 完成**：`src/gateway/{mod,tcp}.rs`；`logic::handle` 改名 `handle_conn` 并放开 `pub(crate)`；`logic::{bind_game,serve}` 保留别名，admin 调用点零改动。
- **S3 完成**：`src/session/mod.rs`；`ConnStat` 整体迁为 `Session::new()`，logic 内 `use crate::session::Session as ConnStat;`，连接主循环一行未动。
- **S4 完成**：`src/auth/{mod,policy}.rs`；`check_login(account, banned)` 与 `may_register_admin(existing, loopback)` 两个纯函数 + 3 个单测；`CLAskLogin` 在 `user.load` 之后按 `user.banned` 真正拒登（此前注释自承「仅记录，未拦截」），admin 注册门改为调用同一判定。
- **S5 完成**：`src/load/registry.rs`；`ServerRow`/`load_servers`/`save_servers`/`find_server` 迁出 admin，`save_servers` 改走 `data::atomic`（此前 `fs::write` 直写，半截注册表会导致自启少起区服且无报错）；4 个解析单测覆盖 8 列新格式 / 6 列老格式 / 缺列 / 区服 #1 共用 data。
- 测试：**91 passed / 0 failed**（87 + 4 exec::json）；启动冒烟：`8090/8091/9100/9110` 四口正常监听，AI 线程在跑（`server.log` 可见 `ai_0001/ai_0002` 行动）。
- **S6a 完成**：`src/exec/json.rs`；logic 里 179 行 JSON 原语删净，只留 `pub(crate) use`。顺带修 bug：`json_conscript_reqs` 原实现从 `start+1` 起数括号，深度在第一对的 `]` 就归零，多张卡一次下发时后面的对全部被截掉（征兵少招、无报错）。
- **S6b 完成**：`src/exec/dispatch.rs`（2,228 行，含文件头说明）；`logic.rs` 的 `fn dispatch` 整块迁出，`logic.rs` 从 8,373 行降到 **6,168 行**；签名里 `ConnStat` 改 `Session`，logic 用 `use crate::exec::dispatch::dispatch;` 接回。
- **S7 完成**：`src/perm/roles.rs`；`may_place_mark`(1/2/5)、`may_approve_join`(1/2)、`may_manage_guild`(1/2) + 2 个单测；`guild_mark::add` 的 `matches!` 与 `guild.rs` 五处 `position == 1 || == 2` 全部改走这里。
- **S10 完成**：`src/logic/{mod,user}.rs`；`UserCtx`/`Hero`/`BattleRecord`/`MarchState` 与 `characters.txt` 序列化整块进 `user.rs`（切分点是「武将持久化对象」注释到 `march_tick` 之前），`mod.rs` 用 `mod user; pub(crate) use user::*;` 保持 `crate::logic::UserCtx` 路径不变；`user.rs` 内 20 个顶层函数与 10 个方法开 `pub(crate)`（父模块看不到子模块私有项，测试要用）。
- **S11 完成**：`src/exec/reply.rs`（1,991 行）；`logic/mod.rs` 剩 1,939 行，只做「接包 → 分发 → 发包 → 到期结算」；27 个渲染函数开 `pub(crate)`，8 个常量与 `Shared` 的 `last_broadcast`/`last_city_push` 一并放开。
- **S12 完成**：`exec/{pb,wire,cmds}.rs`、`load/{tables,config}.rs`、`data/store.rs`；`crate::pb::`/`crate::wire::`/`crate::cmds::`/`crate::gamedata::`/`crate::config::`/`crate::store::` 共 ~90 处引用改写；`src/` 根目录现在只剩 `main.rs`（39 行，纯装配）。
- **S13 完成**：`game/guild.rs` 新增 `GuildStore::my_position`（取当前账号职位），`128/123/139/140/141/145/108` 七处写命令加 `perm::roles::may_manage_guild` 前置校验 + 拒绝日志；新增回归用例 `guild_management_requires_leader_or_vice`（普通成员改公告/撤职/建组/解散全部 `[-1]`，会长改公告 `[1]`，退会 `109` 仍 `[1]`）。
- 测试：**94 passed / 0 failed**；协议探针实测（`probe_dispatch.py`，未装客户端）：`CLAskLogin → LCRetCharLogin 403 (70B)`，随后 `CGConnect → 13~14 个 GCJsonCmd`（2008 世界视图 7,361B 等），搬迁后的分发表在真实链路上工作。
- **S14 完成**：`game/guild.rs` 的 `GuildStore::dissolve(gid)` —— 删 `guilds` 行、`my_guild` 里所有指向它的绑定、`applies` 里对它的申请、`relations` 里它发出的和指向它的关系，`save()` 后逐个清 `guild_groups.txt`（按 `guild_id`）、`guild_marks.txt`（按 `gid`，字段名不同）、`guild_number::clear(成员 uid)`。`108` 分支改为「`may_dissolve_guild`（仅会长）→ 真删 → `[1]`」，`109` 保持人人可点只退自己。新增用例 `chairman_dissolve_cleans_side_files`：副会长（由 `122` 任命）按 `108` 返回 `[-1]` 且公会仍在，会长按 `108` 后成员绑定归 0、编组与标记文件里该 gid 的数据为空。
- **S15 完成**：`load/tables.rs` 补 `XHero{realm,element,root,artifact,formation}` / `XSkill{kind,element,power,mana,target,duration}` 两个类型、`GameData::{x_heroes,x_skills}` 两张表、`parse_xianxia("data/xianxia.txt")`（`xhero` 7 列 / `xskill` 8 列）与 `x_hero()`/`x_skill()` 访问器；`game/mod.rs` 把 `// pub mod xianxia;` 改回 `pub mod xianxia;`。实测 `data/xianxia.txt` 现有 **596 行 xhero + 1,429 行 xskill**（共 2,028 行），编译通过、`xianxia` 自带 5 个单测全部生效。注意：`xianxia::simulate` 目前**没有调用方**（`battle::simulate` 仍是线上战斗入口），属于「可编译可测但未接线」。
- 测试：**102 passed / 0 failed**；S14/S15 后再次启动冒烟（`8090/8091/8800/9100` 四口在听、pid 稳定存活），协议探针 `403 (70B)` + `GCJsonCmd ×14`（最大 11,521B），`server.log` 无 panic。
- **S16 完成**：`game/combat.rs`（121 行）—— 全服唯一战斗入口，`simulate` / `simulate_with(xianxia, …)` / `engine_of(name)` / `init(name)`；`load/config.rs` 加 `battle_engine`（默认 `classic`）与 `--battle-engine` 参数；`main.rs` 启动时 `combat::init(&cfg.battle_engine)`。五处调用点（`logic/user.rs:824,1372`、`game/world.rs:503,515`、`game/exercise.rs:773`）统一改走 facade，签名不变、行为默认不变。实测两条启动路径的日志：`[combat] engine=classic (asked=classic)` / `[combat] engine=xianxia (asked=xianxia)`，两次都能起服并跑通探针。装不配就是 classic，配错（如 `xianxia2`）也落回 classic —— 不会悄悄改战斗手感。
- 测试：**105 passed / 0 failed**，`cargo build --release` 警告 50 条（xianxia 那 20 条 dead_code 因 `simulate` 被 facade 引用而消失）。
- **S17 完成**：`--compare-battle [--level N]` 诊断模式（`game/combat.rs::compare_demo` + `main.rs` 早退分支）：从真实英雄表取 6 张有战斗基值的卡，攻 3 守 3，用同一 seed 跑两套引擎，摘要 + 两份原始战报一起落盘 `battle_compare.txt`。第一次跑就暴露修仙引擎三个缺陷，全部修掉：
  1. `apply_damage` 未按剩余兵力封顶 —— `#3d` 出现 `lost=9000` 而卡只有 3,000 兵（3,000×3），客户端血条会画三倍伤害、战后结算却只掉 3,000。已改为 `min(target.hp)`，与 classic 的 `dmg.min(units[t].hp)` 对齐。
  2. 群攻术法的总伤害被并进「当前普攻目标」那一条 `#3d`，一张卡的血条一次掉三四倍。已拆出 `skill_dmg_on_target`，其余目标的伤害只走各自的 `1n`。
  3. 阵法（id 1..4）与法宝（id 1..7）用 `0l`/`1r` 发原子，而这两个原子的参数位是**技能 id**，客户端表里查不到 → 播报会显示空技能名。已改为只改数值不发原子，并在函数注释里写明「等客户端确认有独立阵法原子再加回来」；真正的术法增益（`200001` 等）仍照常发 `0l`。
  对比实测（seed 20261212，英雄 100012/100014/100374/100376/100434/100438）：等级 30 → classic 2 回合 / 707B、xianxia 2 回合 / 748B；等级 60 → classic 1 回合、xianxia 2 回合。两份战报的 `0e/5p/02/08/09/0a/3b/3d/6t/68/6p/0d/3j` 原子顺序与参数位完全同构。
- 测试：**108 passed / 0 failed**；新增 `damage_is_capped_by_remaining_hp`、`report_3d_never_exceeds_hp`、`engine_sweep_is_stable`（4 个等级 × 40 个 seed × 2 引擎 = 320 场，断言回合 1..=8、兵力不为负、战报非空）。
- **S18 完成**：`logic/` 从 2 个文件变 6 个。`mod.rs` **1,939 → 760 行**，只剩模块声明、常量（`MARCH_SECONDS`/`ENERGY_*`/`NEWBIE_PROTTECT_SECS` 等）、体力规则（`recover_energy`/`deduct_energy`/`in_newbie`/`army_heroes`）、`unix_now` 与测试。四块下沉后统一用 `pub(crate) use conn::*; recruit::*; replies::*; shared::*;` 把名字喊回来，`crate::logic::{Shared, send, recruit_one, …}` 这条老路径全仓未改一行调用点。拆分脚本留在 `tools/split_logic_s18.py` / `split_logic_s18b.py`（按行号区间搬运，可复查）。踩到的坑：`#[derive(Default)]` 与结构体被切到两个文件（E0774），模块声明被切了两遍（E0428）。

## 4.2 「英雄/技能改名」的落地边界（S19 调研，未动客户端）
结论：**改名只能在客户端做，服务端没有这个能力**。事实：

- `load/tables.rs` 的 `HeroBase` 只有 `heroid/quality/skill_init/awake_cost/hero_type/hero_type_availible/sex/country`，**没有 name 字段**；登录包、2008 世界视图、90005 表行都不带英雄名（90005 是战报行）。
- `xianxia_names.txt`（2,827 行：Hero 510 / HeroDes 141 / Skill 1,049 / SkillDes 1,127）是给客户端语言 bundle 用的映射，由 `tools/gen_xianxia_data.py` 从 `_peek/decrypted/.../5atP0l88….dis` 生成，原则是「id 不变、名字等长替换」。
- 客户端语言 bundle 在 APK 里是 `assets/resourceclient_encrypt/1a22d49db891/5atP0l88Qie9z4462911048d121114EB47748W08l4H6.jsc`（625,285 B）。容器为 `EF FE 80` + **只有头 128 字节 RC4 加密**，其余是明文（`_peek/bulkdec.py` 的逆：`rc4(key, data[3:131]) + data[131:]`，key = 文件名前 20 字符隔一位取）。名字常量区在 20 万字节之后，改名完全不碰密文头。
- 常量区布局：`[u32 tag][payload]` 串接；tag 偶数 = UTF-16LE（tag/2 字符），奇数 = 单字节 ASCII（(tag-1)/2 字符）。每个 `<Key>_<id>` 的显示名是**紧邻它之前**的那条记录。
- 严格定位（`tools/patch_xianxia_names.py`，替换后逐条复核，复核数≠替换数就拒绝写盘）实测：**1,472 条可安全替换**，**1,353 条无法定位**——未上架英雄（`未开放` 那批 id）在 bundle 里根本没有独立名字记录，`HeroDes` 的长描述有 16 条定位有歧义。所以生成器给的「510 个英雄全改名」目前只能落地约一半，剩下要么客户端补表、要么接受原名。
- 该工具**没有产出任何 APK**：`stardust_v52_signed.apk` 时间戳仍是 2026/12/03 20:01:54，客户端一个字节未动；`_peek/xianxia_lang_v53.jsc` 的残留临时产物已删除。
- **S19 完成**：`game/ai.rs`（3,843 行）→ `game/ai/{mod,plan,state,tick,act,guild,admin}.rs`。`crate::game::ai::X` 全仓调用点零改动（`mod.rs` 用 `pub(crate) use xxx::*;` 汇总 6 个子模块）。落地时踩到的关键点：**Rust 的可见性按模块算，兄弟子模块互相看不见私有项**，`use super::*` 只带得回父模块重新导出的东西，所以用 `tools/fix_ai_visibility.py` 把 6 个文件里的 85 个条目统一开成 `pub(crate)`（`impl Default` 里的 `default()` 不能带可见性限定符，单独改回）。
- **S22 完成**：`game/guild.rs`（2,596 行）→ `game/guild/{mod,json,members,proto,store,rank,relations}.rs`（313 / 615 / 589 / 412 / 375 / 218 / 127）。切点全部落在原文件已有的分节注释上，条目边界不动；`crate::game::guild::X` 全仓零改动（`mod.rs` 用 `pub(crate) use xxx::*;` 汇总）。踩到的三个坑：① `mod.rs` 里 `use crate::exec::pb;` 与子模块名 `pb` 撞名（E0255）→ 子模块改名 `proto`；② `include_str!("../../data/union_level.txt")` 下沉一层后要改成 `"../../../data/"`；③ 子模块只需要自己用到的 `use`，脚本按 token 粗配 → 多出 9 条 unused_imports，用 `tools/prune_guild_imports.py` 读警告逐条删回 47。另外 `GuildStore` 原来在文件头（留在 `mod.rs`）是私有的，拆后要 `pub(crate)`（`STORES` 是 `pub(crate)`，否则 E0446 类的「更私」警告）。
- **S23 完成**：`logic/user.rs`（2,276 行）→ `logic/user/{mod,city,archive,battle,files,born,rules}.rs`（324 / 668 / 503 / 358 / 187 / 174 / 108）。`impl UserCtx` 被切成三块（城建结算在 `city.rs`，构造与存档在 `archive.rs`），Rust 允许多个 impl 块分处不同模块，调用点零改动。踩到的两个坑：① `city.rs` 里用了 `battle::Fighter`，原来靠 `logic/user.rs` 顶部的 `use crate::game::battle;`，拆后父模块的私有 `use` 不会经 `use super::*` 传下去（E0425 ×3）→ 子模块自己补 `use crate::game::battle;`；② `archive.rs` 只有 `impl` 块、没有自由条目，`pub(crate) use archive::*;` 是空导入（unused_imports）→ 删掉；顺带 `logic/mod.rs` 里那条 `use crate::game::battle;` 也随之失效一并删。
- **S24 完成**：`exec/reply.rs`（1,991 行）→ `exec/reply/{mod,map,shell,world,push,report,user,packet,init,power}.rs`。切点规则改成「对齐条目起始行（含上方文档注释）」——第一版把 `world_view_rect_json` 的 6 行文档注释切在 `world.rs`、函数体切在 `map.rs`，直接报 `expected item after doc comment`，并连带 24 条 E0425 假错（模块整体没解析成功）。另外 `tools/prune_unused_imports.py` 这次误删了 `push.rs` 的 `use std::sync::{Mutex, MutexGuard, OnceLock};`（那几个 static 在后面才用到）→ 给脚本加了「删完立刻重新编译，error 变多就整轮回滚」的防呆。
- **S25 完成**：dead_code 清零。分类标准写在脚本 `tools/drop_dead_code_s25.py` 里：`del` 只放「另一处已有等价实现」的重复函数，`keep` 放「客户端 cmd / 性能优化还没接」的协议面（加 `#[allow(dead_code)]` + 原因，全仓 42 处）。三个坑：① 删 `fort::esc` 时它其实被同样被判死的 `json_of_guild` 调用（Rust 的 dead_code 判定是传递的），删完直接 E0425，只好按原语义补回并单点放行；② `battle::base36` 与 `combat::engine_name` 是**测试专用**的协议契约（`base36(21)=="0l"` 等 5 条断言），按「死代码」删掉会让测试编译失败 → 改成 `#[allow(dead_code)]` 保留，`base36` 按 base36 定义重写了一遍；③ `ai/guild.rs` 的 `world_changed` 两处赋值后面紧跟 `return (..., true)`，赋值永远读不到，删完变量恒为 `false`，把变量一起删掉、兜底分支直接写 `false`。
- 测试：**108 passed / 0 failed**；AI 线程实跑核对（起服 14 秒后日志）：`[ai] ai_0003 gid=9 ally_lands=1331 occupied=1332 cap=6`、`[ai] ai_0003 tier=1 member=1 lv=66 lands=131 heroes=1299 awake=true note=city_attack#711029` —— 公会 tick、等级/占地/英雄成长都还在动，说明 `guild.rs`/`act.rs`/`tick.rs` 的调度没被拆坏。
- **S26 完成**：`dispatch.rs` 2,222 → 2,197 行（净减 25，但真正的收益是把「不能搬」变成「能搬」）。三段：① 62/63/64 撤回臂 → `exec/arms/retreat.rs`，返回 `(String, bool)` 表达原来的 `refresh_attr = true`；② 261/262/263 → `minimap.rs`，700 → `rank.rs`；③ 6 个跨分支标志收进 `CmdCtx`（定义在 `dispatch` 函数之前，字段注释即原来内联的注释），全函数 38 处引用改 `cx.*`，改法是 `tools/ctx_s26.py`：只动 `pub(crate) fn dispatch(` 之后的文本、跳过整行注释、跳过落在字符串字面量里的匹配（否则日志文案 `"[{peer}] conquer denied: ..."` 会被改成 `cx.conquer`），改完 `cargo build` 零警告通过。
- **S27 完成**：cmd 6 整臂（159 行）→ `exec/arms/conquer.rs`；`CmdCtx` 迁到 `exec/ctx.rs`（`pub(crate) struct` + 逐字段注释），`dispatch.rs` 只留 `use crate::exec::ctx::CmdCtx;` 与 `let mut cx = CmdCtx::default();`。搬法用 `tools/splice_conquer_s27.py`：按「16 空格缩进的 `6 => {`」定位起点、向下第一个同缩进 `}` 为终点，**改前断言块里既有 `land_owner` 又有 `cx.conquer_denied`**，命中错块就退出不写盘。`dispatch.rs` 2,197 → 2,023，项目 88 个 .rs / 30,221 行。
- **S28 完成**：再搬 5 条臂，`dispatch.rs` 2,023 → **1,771 行**，工程 90 个 .rs / 30,281 行。`land_drop.rs`（`start` / `cancel`，82 行）承接 56|307 与 308；`guild_mark.rs`（`add_or_edit` / `delete` / `clear_notify`，226 行）承接 621|623 / 622 / 624，接口多带一个 `cmd_id: u32`（621 与 623 共用一条实现、输出码不同）和 `&Shared`（2121/2122 群发）。
- **S28 踩的坑（可复用）**：① 这个文件里 `match` 的 arm 缩进**混用 16 与 12 空格**（前半段 16、后半段 12），任何按「缩进 + arm 名」定位的脚本都得先量一次实际缩进，不能按首个 arm 猜；② `pub(crate) use land_drop as drop_land;` 直接编译失败（E0365：re-export of private module），要么把模块本身写成 `pub(crate) mod`，要么别做别名——两条臂都用 `crate::exec::arms::land_drop::start` 这种全路径最省事；③ 一次 Edit 里把旧表格行当成 `old_string` 写新行，会把上一片（S27）的迁移记录整行吃掉，改表格要「新增行」而不是「替换上一行」。
- **S29 完成**：`625~629`（结构化作戦任务，167 行）→ `exec/arms/guild_task.rs`（154 行，五个函数）。这组是纯 `flow::guild_operation` 转发壳，唯二需要小心的是：① 629 原来整段包在 `(|| -> String {...})()` 闭包里，为的是在 `match` 里用 `return` 早退；搬成独立函数后闭包自然消失，裸 `return` 语义等价，返回码 `[0]/[-1]/[-2]/[-3]/[-4]` 一律照旧；② 628 的权限判定 `creator_uid == self || matches!(official, 1|2|5)` 原样保留（会长/副会长/指挥官，不含官员 3/4）。`dispatch.rs` 1771 → **1,611 行**，工程 91 个 .rs / 30,277 行。
- **S29 实测输出**（新二进制，端口 9100，只读不写数据的那几条）：`627` 列表 → 6 条 / 6,076B；`625 [#1]` → 873B 详情；`625/626/628/629` 打不存在的 `999999` → 全部 `[-1]`（not-found 分支不落盘）。
- **S30 完成**：`30/31/32`（部队编成，267 行）→ `exec/arms/army.rs`（290 行）。抽了个 `fort_of(user, cfg, wid, army_id)` 把三条里重复三遍的「cityWid 或 armyId/10 是否落在自己的要塞上」收成一处。`dispatch.rs` 1611 → **1,348 行**，工程 92 个 .rs / 30,305 行。实测（`10001` 号，`army_max=2`）：`30` 无效英雄 → `{"result":0}`；`31` 无效 → `{"result":0}`；`32` 超编队伍 → `{"result":0}`（日志 `switch rejected ... army_max=2 pos_front=1`）；`32` 合法换位 → `{"result":1}`，日志 `switch heroes army 2 pos 1 <-> army 1 pos 2 (slot 21<->12) heroes Some(1)<->Some(46)`，连换两次已还原。
- **S30 踩的坑**：① 断言写得比事实严——`ARMY_SWITCH_HERO` 那段注释在 `32 => {` **上面**，不在臂内，脚本据此判「命中错块」而中止（中止即不写盘，这是对的，但白跑一轮）；② 模块可见性又一次：`mod army;` + `crate::exec::arms::army::switch_hero` = E0603，必须 `pub(crate) mod army;`（与 S28 的 `land_drop` 同一个坑，说明这条要写进规矩而不是靠记性）。
- **S31 完成**：`21` / `750|751` / `91` 三条臂搬出，`dispatch.rs` 1,348 → **1,211 行**（−137），工程 95 个 .rs / 30,363 行。`land_pick.rs`（`field_info`，76 行）承接 21，`tax.rs`（`revenue`，92 行）承接 750|751，`battle_read.rs`（`mark_all_read`，22 行）承接 91——这是第一次出现「臂自己要往 socket 推包」，所以 `revenue` 的签名从 `(&UserCtx, &str) -> String` 变成 `(&mut TcpStream, &SocketAddr, &Config, &mut UserCtx, u32, &str) -> io::Result<String>`，dispatch 侧写成 `750 | 751 => ...::revenue(s, peer, cfg, user, cmd.cmd_id, &text)?,`。
- **S31 实测输出**（新二进制，端口 9100）：`21 [6,379]` → `[0,"","","",500,500,0,500,0,0,2,2,0]`（城池口径：耐久 500 走 `durability_max`，守军 2/2 走 DB_army_count）；`21 [148,920]`（自己占的资源地）→ `[0,"FZ001","风花雪月","风花雪月",100,100,0,100,0,0,0,100,0]`；`21 [123,893]` / `[147,892]`（AI 的地）→ 归属名 `夜霄玄客` / `南战战`、公会 `风花雪月`、守军 `5000/5000` 与 `100/100`、耐久 `1/1`；日志 `field info (123,893) wid=1230893 code=41 lv=4 res=木材地+420 garrison=5000/5000 owned=false dur=1/1`。`750 [0]` → `{"result":1}` + 90005 `[[2,"Tb_user_revenue",{"userid":10001,"force_count":0,"revenue_info":"1797081657,51000",...}]]`；CD 内再发 → `{"result":0}`（日志 `tax cmd=750 ok=false entries=1`）；`751` → `{"result":1}`（日志 `rev_time=0`）；`91` → `{"result":1}`（日志 `mark all battle reports read (1000192)`）。
- **S31 踩的坑**：① `tax.rs` 第一版直接 `s.write_all(&Packet::new(...).encode())`，跟原来的 `logic::send` 相比少了 `<- TX id=... len=...` 那行日志、也少了 `flush`；改成 `crate::logic::send(s, peer, Packet::new(...))?` 后行为与搬前逐字节一致（这也说明**凡是臂里要推包，先看原臂用的是不是 `send()`，抄它别抄 `wire`**）。② 三个新模块建好但没接线时 `cargo build` 会立刻报 `dead_code`，所以「建模块」和「改 arms/mod.rs + 替换臂」必须在同一轮里做完再编译，否则警告数不等于 0。③ `21` 的入参是**格坐标 `[x,y]`**，`wid = x*10000+y`，探针直接传 wid 会打到别的地块上。
- **S32 完成**：`13|14|15` / `16` / `19` → `exec/arms/build.rs`（`upsert` / `cancel` / `finish_now`，105 行含注释）。这是第一次统一用「返回 `(String, bool)`、由 dispatch 决定要不要置 `cx.refresh_attr`」的签名风格（`retreat` 当年用的是 `(String, bool)` 的同一思路，现在扩成预算内标准）。`dispatch.rs` 1211 → **1162 行**。
- **S32 实测**（新二进制，端口 9100，账号 `10001`，市政厅 buildId=10）：`14 [1480917,10]` → `{"result":1}`，日志 `build 10 queued 6 -> 7 state=1 start=… end=… (90s)`；队列占用时再发 → `{"result":0}`，日志 `build 10 rejected cur=6 next=7 busy=true`；`16` → `{"result":1}`；`14 [148091710]`（`build_id_u` 单参数形态）→ `{"result":1}`；`19` → `{"result":1}`（等级真到 7）；`15` → `{"result":1}`，日志 `build 10 queued 7 -> 6 state=2 (100s)`；随后 `13` 落在在建格 → `{"result":0}`。
- **S32 踩的坑（bad 但重要）**：搬完首跑 `cargo test --release` 出现 **105 passed / 3 failed**，重跑立刻 108 全绿；停掉区服后 8 连跑全绿、开着区服又 6 连跑全绿——**这个 flake 就是历史遗留的那一条**（本次仍然没抓到失败用例名，`cargo test` 的 FAILED 行没被 PowerShell 捕获到）。已知事实：测试与运行中的区服共用 `data/` 目录，AI tick 每 ~4s 写 `characters.txt`。下一步处理方向（未做）：给测试用独立 `--data-dir` 或 `TEMP` 副本，从根上消掉共享写。

- **S33 完成**：`33|37` / `35` → `exec/arms/conscript.rs`（`start` / `cancel`，68 行）。`dispatch.rs` 1162 → **1127 行**；工程 97 个 .rs / 30,452 行。
- **flake 定位（结论，重要）**：S32/S33 各出现一次「编译后首跑 105/108、106/108，重跑即全绿」。做过三组对照：① 区服在跑 + 已编译 → 12 连跑全绿；② 停区服 → 8 连跑全绿；③ 停区服 + 强制重编译（`touch src/main.rs`）后立刻跑 → 两次全绿。结论：**不是搬代码引入的**，而是 `cargo test` 与运行中的区服共用 `data/` 目录——AI tick 每几秒重写 `characters.txt`（975 KB），测试读写同一批文件时偶发看到半截/被别人覆盖的内容。此后流程改为：**跑测试前先停区服，跑完再起**（本会话 S33 起已按此执行，未再复现）。根治方案仍未做（让测试用独立 `--data-dir` / `TEMP` 副本），留给 S45。

- **S34 完成**：`202/204/208/211` → `exec/arms/mail.rs`（54 行，四个函数 + `mail_id` 解析），`22` → `land_pick.rs::militia`（与 `field_info` 共用「主城/自己的地 = 已占领 = 0 守军」口径）。`dispatch.rs` 1127 → **1092 行**。
- **S34 顺手修的真 bug（邮件 id 恒为 0）**：旧解析是 `text.trim().trim_start_matches('[').split(',').next()`——客户端发的是**单元素** `[1]`，没有逗号，去头不去尾得到 `"1]"`，`parse::<i64>()` 失败 `unwrap_or(0)`，于是 `204`（标记已读+拉详情）和 `208`（领附件）**永远作用在 0 号邮件**：日志前后对照 `mail read id=0` / `mail claim id=0 -> [0]`（修前）→ `mail read id=1` / `mail claim id=1 -> [1]`（修后），`202` 收件箱首封的 read 标志从 0 变 1。修法：两端都 trim（`trim_end_matches(']')`）。
- **S34 踩的坑（很值钱）**：`tools/splice_s34.py` 里把「注释 + 单行臂」写成了一个**含 `\n` 的列表元素**，而定位函数会「向上吃掉连续 `//` 行」——那个元素以 `//` 开头，于是被下一条臂（204）的注释回扫整块吞掉，`202` 臂凭空消失，编译直接报 `function inbox is never used` + `inbox_json is never used` + `seed_legacy is never used`（三条 dead_code 串成一条链，正好指认缺口）。**规矩：切片脚本里一个列表元素只能是一行**，多行就用多个元素；否则注释回扫会误吞。

- **S35 完成**：`10`/`11` → `exec/arms/report.rs`（44 行），`504` → `exec/arms/guide.rs`（31 行）。`dispatch.rs` 1092 → **1059 行**；工程 100 个 .rs / 30,536 行。
- **S35 实测（pb 段是重点）**：`10` 回 `json=2B`（`{}`，非空，避免重发）+ **pb=40,451B** 的战报列表；`11 [1]` 回 `json=2B` + pb=329B；`504 [5]` / `504 [2]` 都回 12B，日志 `guide record raw=5 -> stored 15`、`raw=2 -> stored 15`——**只前进不后退**语义在搬动后仍然成立。
- **S35 踩的坑**：`mod report;` / `mod guide;` 写成私有 `mod` 后，`dispatch` 里 `crate::exec::arms::report::list` 直接 **E0603 module is private**（这是第三次同一个坑：S28 `land_drop`、S30 `army`）。这次没有打补丁，而是把 `arms/mod.rs` 整个重写成「所有臂模块统一 `pub(crate) mod` + 末尾只留 4 个 `pub(crate) use` 给老调用点」，以后新建模块照抄这一版即可，不会再踩。

- **S36 完成**：`53/54/55` → `exec/arms/fort.rs`（100 行）。这是第一条需要 `&Shared` 的臂（三处 `broadcast_world(cfg, shared, user.region)`）——广播必须发给**同区所有在线连接**，不能降级成单连接回包。`dispatch.rs` 1059 → **991 行**。
- **flake 根治（S32/S33/S36 三次复发的那个）**：抓到了失败用例——`game::guild::members::tests` 的四条（`apply_is_pending_until_approved` / `other_guild_overview_hides_notice` / `guild_management_requires_leader_or_vice` / `chairman_dissolve_cleans_side_files`），断言值 `left: 7 right: 0` 说明测试目录里**已经有 7 个公会**。根因：`members::tests::tmp()` 用 `sd_guild_<tag>_<pid>` 建目录，而 Windows 会复用 pid，上一轮跑测留下的 `guilds.txt` 被当成本轮初始状态。修法：`tmp()` 里先 `remove_dir_all` 再 `create_dir_all`。修完 **15 连跑 108 全绿**（此前最长一段是 11 连跑后必炸一次）。**注意：其他模块的测试目录也是 `pid` 命名（`sd_mail_*`、`sd_chat_*`、`sd_world_*` 等约 20 处），同样残余风险，只是它们不断言绝对 id 所以没暴露——S45 统一加时间戳 nonce。**
- **S36 风险（明确记录，未验）**：要塞建造**成功路径**没测到——`10001` 四种资源只有 `[2480,3950,2270,5000]`，而造价是 `8000/10000/8000/8000`；试过用 `872`（每次 +200）连发 60 次补资源，实测只累积了 +800（`have=[3280,4750,3070,5800]`，**连发会被丢**，原因未查：疑似服务端每轮 select 只消费有限个包）。所以本轮只验了三条拒绝路径。`flow::fort` 的 `build` 本体有单测覆盖，臂内只剩「扣资源 + save + 广播」三步。**S45 补测时不要用连发 872 的办法，改用单发 + sleep 0.3s 循环或直接在测试里构造 user。**

- **S37 完成**：`exec/arms/noop.rs`（36 行）——两个回包常量 + 两份索引表。`dispatch.rs` 991 → **992 行**（净 +1，这一片故意不加行数收益：它解决的是「空转命令散落在 match 里、没人知道为什么空转」）。
- **S37 踩的坑**：索引表常量没被引用 → `dead_code` 两条警告。**不能**用「在注释里写 RESULT_ONLY」蒙过去（注释里的名字不算引用）；正确做法是 `#[allow(dead_code)]` + 注释写明「权威副本在 match 臂，这里是给人看的索引」。

- **S38 完成**：`501`/`502` → `exec/arms/profile.rs`（36 行），`871`/`872` → `exec/arms/progress.rs`（38 行）。`dispatch.rs` 992 → **982 行**。
- **S38 踩的坑（切片脚本的老毛病又犯一次）**：`locate()` 会「向上吃掉连续 `//` 行」，而 `501` 上方紧贴着**属于下一条臂**的公会注释块（`// 公会（UNION_*）写类 cmd…`），于是那三行解释被一起吞掉。已手工补回。**规矩升级：切片脚本的注释回扫最多吃 1 行，多行注释必须按内容断言匹配**（S34 是「元素里带 `\n`」、S38 是「注释块吞注释块」，都是同一类边界问题）。

- **S39 完成**：`821..=827` → `exec/arms/exercise.rs`（60 行）。这一片第一次把臂**从「自己发包」改成「返回待发包」**：返回 `Vec<Packet>` 而不是编码后的字节，是为了让 dispatch 仍然用 `logic::send` 发（保留 `<- TX id=… len=…` 日志），避免自写 socket 丢日志（S31 在 `tax.rs` 已经踩过一次）。`dispatch.rs` 979 → **961 行**。
- **S39 实测**：`827 []` 真打了一场演武，回 `[1,[1000193]]`（新战报 id），`push=true` → 90005 两条（演武行 + 战报行）；`824/825/821` 回 `{"result":1}` 且带 90005；`826 [1,0]` 回 `[0,[0]]`（阵容空）。登录后无异常重连，说明「改返回推送」没有打乱连接线程的发送顺序。

- **S40 完成**：31 条公会指令 → `exec/arms/guild_cmd.rs`（108 行，`handle()` 返回 `GuildOutcome` + `queue_relations()`）。这是本计划里最硬的一片：4 个钩子（公会名同步 / 介绍重推 / 要塞名牌编号 resync / 公会主页 / 2131 关系广播）一个都没丢，全部由 dispatch 按 `out.*` 字段执行。`dispatch.rs` 961 → **935 行**。
- **S40 实测**：`139 [1,[[1,1]]]` → `[1]` 且紧跟 90005（`refresh_attr` 钩子），`128` / `114` → `[1]`；`101 [100]` → `[-1]`、`631 []` → `[-1]` 时**没有**额外的 90005 / 2131（负向验证：`starts_with("[1")` 判据没被搬坏）。成功态捐献/关系变更需真实钻石与关系参数，本轮只验了负向分支。

- **S41 完成**：`3`/`2` → `exec/arms/character.rs`（63 行），`641` → `exec/arms/nation.rs`（44 行）。`dispatch.rs` 935 → **878 行**。建号测试按约定**只用 `rtest3`（uid 320003）**，`10001` 的 100+ 块地和英雄一点没动。
- **S41 踩的坑**：`replies_for` 的归属搞错了——它**不在** `exec::reply` 里，在 `logic`（`logic/replies.rs` → `pub(crate) use replies::*`）。写成 `use crate::exec::reply::replies_for` 直接 **E0603 function import is private**。另有一次 `use std::net::SocketAddr` 未使用（`rename`/`create` 都不需要 `peer`）→ `unused import` 警告。**规矩：搬臂前先确认每个辅助函数的真实路径，别按名字猜层级（`exec::reply` 与 `logic::replies` 都有 reply 字样）。**

- **S42 完成**：`301` → `exec/arms/recruit.rs`（52 行）、`400` → `task.rs`（35 行）、`1001` → `ai_host.rs`（39 行）。`dispatch.rs` 878 → **810 行**。抽卡实测把 10001 的武将池从 105 张加到 110 张（单抽 1 + 十连 5，日志 `recruit -> hero uid=110 id=100349`）。

- **S44 完成**：`dispatch.rs` 804 → **441 行**，回包骨架整体进 `exec/deliver.rs`（410 行，其中 30 行是文件头 + 顺序说明）。`dispatch()` 现在只做三件事：解包 → `match cmd.cmd_id`（全区一行调用）→ `deliver(...)`。签名 `deliver(s, peer, cfg, shared, user, cmd, text, reply, build_finished, dropped_due, cx) -> io::Result<()>`，把原先藏在函数体里的两个局部量（`build_finished` / `dropped_due`）显式传参，`cx` 借可变引用——**没有引入任何新的全局状态**。
- **S44 踩的坑（切片脚本层面，值得记）**：骨架区尾部有一对**缩进与语义不符**的括号——第 794 行 `            }`（12 空格）其实是某个裸块 `{ … }` 的收尾，第 795 行 `        }`（8 空格）才是 `wire::CG_JSON_CMD` 分支的收尾。第一次按「到 `event_changed` 块结束」截到 793，dispatch 立刻 `error: unexpected closing delimiter: } @ 442`（`-> {` 在 189 行未闭合）。判据不能靠缩进猜，改成「以 `wire::LC_RET_CHAR_LOGIN` 这条后继臂为锚点往上退回两行」，并在脚本里断言这两行的**精确字符串**。教训与前几片一致：**切分点必须用「唯一特征行 + 精确断言」定位，不能用缩进层级推断**。
- **S44 另两处小坑**：① 新模块忘了在 `exec/mod.rs` 声明 → `E0433 cannot find deliver in exec`；② `dropped_due` 的真实类型是 `Vec<(i32, i32)>`（原以为是 `u32`），参数写成 `&[(i32, u32)]` 后 body 里的 `for (w, _) in &dropped_due` 变成 `&&[...]`（`E0277 is not an iterator`），一并改成 `&[(i32, i32)]` + `for (w, _) in dropped_due`。

- **S45 完成（收尾验收）**：`src/testutil.rs`（32 行，`#[cfg(test)]`）提供 `tmp(tag)`，目录名 `sd_<tag>_<pid>_<纳秒>_<序号>`；`tools/splice_s45_nonce.py` 一次性替换 **13 个文件 / 21 处**（`data/{atomic,chars}`、`flow/{fort,guild_operation,guild_operation_ai}`、`game/{chat,guild_group,guild_mark,guild_number,mail,world×6,guild/members}`、`logic/mod.rs×4`）。这才是 S32/S33/S36 三次 flake 的**根因治理**——之前只在 `members::tests::tmp` 里补 `remove_dir_all`，其余 20 处仍靠「不断言绝对 id」侥幸不挂。
- **S45 回归闸门**：`tools/probe_all.py` —— 14 条**只读**命令（501/261/262/263/700/62/10/22/552/85/100/871/90003/199），逐条打印「回包字节 + 同批复推 pid」，全绿退出码 0、有红退出码 1。实测 `GREEN: 14 条全绿 / exit=0`，其中 `261 → 13B`、`700 → 1,603B`、`871 → 100B`、`90003 → 12B + 2008 + 90005`。
- **S45 顺手清 warning**：测试构建原本 7 条警告（`guild_operation` 的 `base(dir)` 未用参数与 `let mut o4`、`task::tests::def` 与 `world::city_defenders` dead_code、`logic/mod.rs` 三处 `fort::build` 未消费 `Result`），现在 `cargo test --release` 也是 **0 warning**。`cargo build --release` 侧保持 0 warning。
- **S45 最终口径**：`src/` 下（排除 `*.bak_*`）**114 个 .rs / 31,006 行**；`exec/dispatch.rs` **449 行**（S6b 迁出时 2,228 行，累计 **−79.8%**），`exec/deliver.rs` 410 行，`exec/arms/` 29 个模块。

- **S46 完成（要塞成功路径探针 + 两个真 bug）**：为了补「`53` 建造成功」这条此前只验过拒绝路径的空白，写 `probe_s46.py` 用 `872` 单发（0.32s 间隔，连发会被 select 丢包）补资源。连补三轮、每轮 15 次（+9,000/资源）后 `53` 仍回 `[-1]`、日志永远 `res_not_enough`，顺着这条线挖出两个**与要塞无关的底层 bug**：
  1. **`UserCtx::save()` 从不写 `player_state.txt`**（`logic/user/archive.rs`）。它只写 characters / builds / build_queue / exercise / diamond，资源 `res` 只在内存里——领奖加了多少都不落盘，重启即丢，于是 `53` 永远按登录时那份旧值判资源。修法：`save()` 里补 `write_player_state(data_dir, account, &self.res, self.nation)`。
  2. **`.txt` 首行被 UTF-8 BOM 顶掉**（`data/chars.rs`）。`\u{feff}` 不是空白字符、`trim` 不剥，首列变成 `"\u{feff}10001"`，于是「按账号匹配」永远匹配不到第一行：读的时候静默跳过、写的时候静默不改。`data/player_state.txt` 正好是 BOM + **两条 10001**，读走第二行、写只改第二行，第一行成了活僵尸（值 `1856/3740/1292/4568`）。修法：`read` / `update` 在入口 `strip_prefix('\u{feff}')`。
  - 数据清理：`data/player_state.txt` 去 BOM + 按账号去重（保留最新那条 `3280 2750 3070 5800`），原文件备份为 `player_state.txt.bak_s46_bom`。
  - 回归用例：`logic::energy_recovery_tests::save_persists_resources`（save 后 `read_player_state` 必须读到新值，且第二次 save 是覆盖不是追加）、`data::chars::tests::bom_prefixed_first_row_is_reachable`（BOM 文件首行可读可改、其余行不动）。
  - 实测：`cargo test --release` **110 passed**；三次独立连线各发一次 `872`，日志 `res=[3480,2950,3270,6000]` → `[3680,...]` → `[3880,3350,3670,6400]`，文件同步为 `10001 3880 3350 3670 6400 0`（**跨连接、跨重启都在**）。要塞成功路径：`53 [1490915,0]` → `[1]`，落盘行 `1490915 9 10001 FZ001 1 0 1797085065 1797101265 编组01安提普斯`，日志 `fort build wid=1490915 gid=9 lv=1 end=1797101265`；随后 `54 [1490915]` → `[1]`，文件回到 12 行、日志 `fort remove wid=1490915 ok`。
- **S46 数据体检（顺手做的同族排查）**：对 `data/*.txt` 全量扫「UTF-8 BOM + 首列重复」，剔除 `.bak*` 后 11 个文件命中，逐个判性质：
  - 真问题只有两个：`ai_plan.txt` 带 BOM（首行 `# AI 玩家…` 被跳过）、`diamond.txt` 里 `10001` 两行重复（值相同，`read_diamond` 取第一条）。已修：`ai_plan.txt` 只剥 BOM（备份 `.bak_s46_bom`），`diamond.txt` 按账号去重保留最后一条（16 行，备份 `.bak_s46_dup`）。
  - 其余是**误报**（这些文件本来就是一列多行，不是账号键）：`battles.txt`（战报历史，10001 有 259 行）、`field_events.txt`、`union_chat.txt`、`guild_op_forts.txt`、`ai_task_phase.txt`、`account.txt`（格式不同）、`task.txt` / `xianxia_names.txt` / `team_presets.txt`（首列不是键）。

- **S47 完成（分层依赖审计 + `log_line` 下沉）**：分层之前只是「文件放在哪一层」，没人验证**依赖方向**。新增 `tools/layer_audit.py`：按 `crate::<模块>` 引用统计十条分层的依赖方向（`data 1 → logic 10`，只允许依赖更低层），首跑结果 **356 处逆向依赖 / 13 组**，最大三组 `exec→game 120`、`game→logic 48`、`exec→flow 43`。其中最容易也最没道理的一组是**日志**：`log_line` 住在 `gateway::http`，于是 ③④⑤ 层每次写日志都成了「依赖 ⑨ 网关层」（`exec→gateway 29` + `game→gateway 13` = 42 处）。已新建最底层 `src/log.rs`（53 行，原实现原注释整体下移：单句柄、480 字符截断、不 `println!`），41 个文件的 47 处引用改指 `crate::log::log_line`，`gateway::http` 只留一条 `pub use` 兼容旧路径。
  - 结果：**356 → 314**，13 组 → **11 组**，`exec→gateway` 与 `game→gateway` **双双归零**。`cargo build --release` 0 warning、`cargo test --release` **110 passed**、`probe_all.py` 14 条全绿、`server.log` 正常增量（`log mtime 22:47:00 → 22:47:46`）。
  - **为什么不做成「必须为 0」**：剩下两组是结构性互依，硬清只会把环挪位置，不会消失 ——
    ① `game` ↔ `logic`：`UserCtx` 里的 `marches: Vec<MarchState>` 要让玩法层读，而玩法层又要回调状态；把 `UserCtx` 搬成独立模型层，`model → game` 立刻变成新的逆向引用。
    ② `gateway` ↔ `logic`：`logic` 调 `gateway` 起监听，`gateway` 收连接回调 `logic::handle_conn`，天然成环。
    所以闸门改成**棘轮**：`--save-baseline` 把当前 314 处写进 `tools/layer_audit_baseline.json`，`--gate` 只拦「某组比基线更多」（`GREEN(棘轮): 总量 314 ≤ 基线 314，无新增组`）。宁可诚实记录 314，也不为指标好看写假的重导出。
  - 下一步优先级（按杠杆排）：`exec→game 120` 里的 `log_line` 已经归零，剩下的是臂直接调玩法层（应当经 `flow` 收口）；`game→logic 91 处` 要等 `UserCtx` 真正独立成模型层，属大手术。

- **S48 完成（命令臂分层收口：`exec/arms` → `flow`）**：`src/exec/arms/` 里 13 个文件 / 50 处 `crate::game` 全部迁到 6 个新 flow 模块，命令臂只剩参数解析 + `flow::…` 调用 + 回包/推送组装。迁移清单：
  - `flow::conquer`（32 行）：出征的地面事件（`event::at/drop_at`）、敌对判定（`guild::guild_id_of/hostile_between`）、不可占领地形（`land::is_special` + `world::is_city/is_city_area`）；
  - `flow::land_info`（32 行）：`21/22` 的城池面板（`world::city_panel`）、资源地定义（`land::land_def/GARRISON_MAX`）、归属与公会名（`guild::land_owner_of/guild_name_of`）；
  - `flow::guild_ops`（161 行）：31 条 `UNION_*` + `621~629`；回包与 4 个后处理钩子收进 `CmdReply`（比 `GuildOutcome` 多一个 `reload_guild`，只有建会/入会/退会重读公会名），标记 CRUD / 红点 / 冷却 / 行 JSON 一并包住；
  - `flow::mail`（26 行）：`202/204/208/211` 的收发与已读；
  - `flow::tax`（43 行）：`750/751` 的 CD、免费 3 次、强征 3 次（`TaxState` 定义在 `game::tax`，直接收 `&mut TaxState`，所以**不新增** `flow→logic`）；
  - `flow::misc`（57 行）：`400/501/502/700/871/872/1001/821~827`（任务发放、个人介绍、排行榜、天下大势、AI 托管、演武）。
  - 结果：`exec→game` **120 → 70**，`exec/arms` 内 `crate::game` **50 → 0**；逆向依赖总量 **314 → 311**；`exec→flow` 43 → 82（预期：臂改为经 flow）；`flow→game` 34 → 41（预期：按 `use crate::game::{…}` **每文件 1 处**计）；`flow→logic` 5 → 6（`flow::misc` 需要 `UserCtx`：`task::grant` 与 `exercise::exercise_cmd` 的签名就是 `&mut UserCtx`）。`cargo build --release` 0 warning、`cargo test --release` **110 passed**、`probe_all.py` 14 条全绿。
  - **新硬规则（不吃棘轮）**：`tools/layer_audit.py` 见到 `src/exec/arms/` 下有 `crate::game` 直接判红并打印 `文件:行号`（负向验证：临时插一行 → `RED(硬规则): exec/arms 直接引用 crate::game 1 处 / exec/arms/_hardrule_probe.rs:4`、exit=1）。理由：命令臂是最外层协议适配，玩法规则必须经 `flow`；否则新臂会继续复制「直接调 game」的写法，棘轮只能记录不能阻止。

- **S28 实测输出**（新二进制，端口 9100）：

```
56  放弃开始 -> {"result":1} | 推送 [2008, 90005]
308 取消放弃 -> {"result":1} | 推送 [2008, 90005]
624 清红点   -> [0]         | 推送 [90005]
621 建标记   -> [0]         | 推送 [100, 2008, 2121, 90005]   mark id = 2
622 删标记   -> [0]         | 推送 [2122]
```
- **S27 顺手修的真 bug**：cmd 6 走「没有落地占领」分支时（同槽位还在行军 / `wid<=0` / 目标归他人且公会不敌对 / 特殊地形与城池格），代码会 `pushes_for(6)` 把 `pushes.txt` 里那条「新占地块」夹具推给客户端，而夹具里的 `{target_wid}` / `{land_name}` / `{protect_end}` 只有 `conquer_extra()` 会替换，这里传的是空的 `drop_extra` → **占位符原样上线**：日志里就是 `"wid":{target_wid},"name":"{land_name}","protect_end_time":{protect_end}`，客户端会把别人的地画成自己的、名字显示成 `{land_name}`。修法是该分支对 `cmd_id == 6` 直接 `continue`（2008 已按视野重推过，地图没变不需要地块行）。证据：修复前日志 2 条占位符推送（`1797080457`、`1797080460`），修复后同场景只推 2008，日志零占位符。
- S26 的两条硬坑（写新探针时踩的，S27 继续用同一个探针）：① 老的 `probe_dispatch.py` 只解包头不解 body，新探针一开始用「0.3s 超时 + `find(MAGIC)` 重同步」，一遇到 100KB+ 的 90005 推送就把半包截掉、整条流从此错位，表现为 5 条命令全部 `NO REPLY`（服务端日志里其实全都回了）；改成后台线程收流、只在整包到齐时消费才通。② body 的异或相位是 **10** 不是 0（服务端 `wire::mask()` 从包头第 0 字节开始按 `Pinot20161213` 循环异或，`HEADER=10`），相位错了解出来是 `1063082343` 这种垃圾 cmd_id。
- 测试基线仍 108。要留意一次 107/108：`cargo build` 后第一次 `cargo test --release` 出现 1 条失败，随后连跑 14 次全绿、未复现（怀疑与同一时刻正在运行的区服写 `data/` 有关），**没有记录到具体用例名**——下次再遇到先抓 `failures:` 段再结论。
- **S8 完成**：`gateway/{http,admin_http}.rs`（`admin.html` 同移，`include_str!("admin.html")` 靠同目录才不断）；后台 `GET /` = 200 / 37,448 B / `<title>Stardust 运营后台</title>`，登录口 200。
- **S9 完成**：`src/flow/`（`guild_operation` 1,515 + `guild_operation_ai` 529 + `fort` 341 + `army_eval` 177）、`src/game/`（17 个系统，`ai` 3,842 / `guild` 2,418 / `world` 1,287 …）。
- **顺带发现**：`src/game/xianxia.rs`（631 行，修仙版战斗模拟）**从来没被编译过** —— 它 `use crate::gamedata::{XHero, XSkill}`，而 gamedata 里没有这两个类型，`GameData::x_hero/x_skill` 也不存在。属于未完成实验分支，我在 `game/mod.rs` 里注释掉并写明复活条件，没有假装它可用。

## 4.1 最终目录（行数）

```
```
src/  main.rs 58（装配：读配置 → 启动网关 → 起管理端）+ log 53（最底层日志）+ testutil 32（仅 test 编译）
├── load/      config 138  registry 162  tables 629  mod 8        ← 加载层
├── data/      atomic 78  chars 101  store 7  mod 14             ← 数据层
├── exec/      pb 763  cmds 459  dispatch 449  deliver 410
│   │          json 229  wire 150  ctx 31  mod 15               ← 原子执行层
│   ├── arms/  army 290  guild_mark 222  conquer 170
│   │          guild_task 152  guild_cmd 99  build 102  fort 100
│   │          land_pick 93  tax 60  land_drop 82  conscript 68
│   │          exercise 63  character 63  mail 54  retreat 53
│   │          recruit 52  mod 52  nation 44  report 44  ai_host 39
│   │          progress 38  profile 36  task 35  noop 31  guide 31
│   │          minimap 27  battle_read 22  fallback 21  rank 11   ← 原子执行·命令臂（S26–S48）
│   └── reply/ map 512  shell 484  world 274  push 199  report 157
│              user 131  packet 123  init 66  mod 48  power 41   ← 原子执行·回包（S24 拆）
├── flow/      guild_operation 1515  guild_operation_ai 529
│              fort 349  army_eval 177  guild_ops 161  misc 57
│              tax 43  conquer 32  land_info 32  mail 26         ← 组合层（S48 新增 6 个）
├── game/      world 1287  exercise 1026  task 814  land 684
│              battle 445  event 364  guild_mark 462 guild_group 300
│              mail 295  guild_number 268  tax 181  chat 158
│              heroexp 145  place 118  combat 121
│              xianxia 631(已编译/可切换)                          ← 玩法层
│   ├── ai/    act 1294  guild 805  tick 691  state 440
│   │          plan 362  admin 177  mod 127                      ← 玩法层·AI
│   └── guild/ json 615  members 589  proto 412  store 375
│              mod 313  rank 218  relations 127                  ← 玩法层·公会（S22 拆）
├── logic/     mod 748  conn 571  shared 376  recruit 174
│   │          replies 114                                       ← 会话/运行态
│   └── user/  city 668  archive 503  battle 358  mod 324
│              files 187  born 174  rules 108                    ← 会话·玩家状态（S23 拆）
├── perm/      roles 50  mod 8                                   ← 权限层
├── session/   mod 65                                            ← 会话层
├── auth/      policy 64  mod 7                                  ← 鉴权层
├── gateway/   admin_http 1503  http 356  tcp 58  mod 11          ← 网关
└── ## 侧支 P2P：N/A（项目内不存在）
```
- 编译警告：**0**（`cargo build --release` 干净）。S25 处理完 45 条：8 个「已被等价实现取代」的重复函数直接删，其余「命令/优化点还没接」的协议面加 `#[allow(dead_code)]` + 一行原因（全仓 42 处，逐处写明为什么留）。`cargo test --release` 的 `--tests` 剖面仍有 7 条（测试专用 helper + `unused Result`），不影响交付二进制。

## 5. 不做什么

- 不引入异步运行时（thread-per-conn 在 10~30 人规模够用，改 tokio 是另一场手术）；
- 不换存储引擎（平面文件 + 原子写已可接受；`data` 层留好接口，将来换 SQLite 只改这一层）；
- 不做 P2P（不存在，也不需要：所有状态在服务端）。

## 6. 后台 AI 接口（S20）

`ai::host_list` / `ai::is_hosting` / `nudge_now`（原 `kick`）原本是死代码：只有玩家侧 `dispatch` 的 341 能开关托管，后台没有入口。S20 把三条路由补到 `gateway/admin_http.rs`（统一挂在 `api_authed` 下，需管理员 Bearer）：

| 方法 | 路由 | 入参 | 说明 |
|---|---|---|---|
| GET | `/api/ai/hosts?server=N` | — | `{ok,server,hosts:["88888"],running}`；`running` = 该区服 AI 线程是否活着 |
| POST | `/api/ai/host` | `{server,account,on?}` | 开关托管，写 `data/ai_host.txt`；`on` 省略 = 反转当前状态。关托管时把在途行军交接回玩家存档 |
| POST | `/api/ai/nudge` | `{server,account}` | **不是踢人**：只把该 AI 的 `next_tick` 归零，让它下一轮立刻行动；存档/托管/行军一律不动 |
| GET | `/api/ai/list?server=N` | — | 原有计划列表，新增 `hosts` 字段 |

命名坑：旧名 `kick` 被误读成「踢人」，历史上还配了「正在托管不能踢」的守卫——错的。改名为 `nudge_now`，守卫删掉，注释写明语义。

实测（127.0.0.1:8091，临时管理员账号，测完恢复 `admins.txt` 与 `ai_host.txt`）：

```
GET  /api/ai/hosts            -> {"ok":true,"server":1,"hosts":["88888"],"running":true}
POST /api/ai/host  on=true    -> {"ok":true,"hosting":true}     再查 hosts -> ["88888","10001"]
POST /api/ai/host  on=false   -> {"ok":true,"hosting":false}    再查 hosts -> ["88888"]
POST /api/ai/nudge ai_0001    -> {"ok":true}
POST /api/ai/nudge ai_nope    -> {"ok":false,"error":"AI 不存在或区服未运行"}
POST /api/ai/host  缺 account -> {"ok":false,"error":"缺少 account"}
```

**前端（S21）**：`gateway/admin.html` 的 AI 页原来只有 `ai_*` 行，「立即行动」走的是 `/api/ai/update` 的 `trigger`（同一语义，保留为兼容入口）。真正缺的是托管名单——被托管的是**真实账号**，不在 `ai_*` 列表里，所以单独加了「代管真实账号」卡片：`loadAiHosts()` 拉 `/api/ai/hosts`，账号渲染成 `tag open` 徽标 + `×` 关闭；输入框 + 「开启托管」调 `/api/ai/host`。区服未运行时卡片照常显示名单，并提示「名单仍可读写，AI 线程启动后生效」。

托管开关实测（模拟前端发的 `on:1` / `on:0`）：

```
on:1   -> {"ok":true,"hosting":true}
on:0   -> {"ok":true,"hosting":false}
无 on  -> {"ok":true,"hosting":true}     （反转）
再省略 -> {"ok":true,"hosting":false}    （反转）
末尾 ai_host.txt 仍只有 88888，未留脏数据
```
