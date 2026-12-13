# stardust-mock

给《Stardust: Burning Lands》(com.pinotnoirgames.stardustbl 0.2.30) 用的本地假服务器。
纯 Rust 标准库，无第三方依赖。

## 现在能做什么

- **一个进程托管多个区服**：每个区服有自己的一套监听端口（游戏 TCP / 登录 HTTP / 更新 HTTP）
  和自己的存档目录，互不影响；后台里点一下就能启停其中一个。
- **运营后台**：管理员登录/注册 → 区服管理（建服、改端口、开放/维护/关闭、启停、删除）
  → 玩家管理（改档、封禁/解封、删除）。
- 监听登录 HTTP（8090）和更新 HTTP（8800），返回服务器列表。
- 监听游戏 TCP（9100），按客户端真实线格式收发包：
  - 10 字节包头：`u16 包ID | u32 保留 | u24 长度 | u8 标志`
  - 整包用 `Pinot20161213` 循环异或，每包前面再带 3 字节明文魔数 `$-$`
  - 登录包 `CLAskLogin(450)`：`u8 长度 + 登录串`
  - 回包 `LCRetCharLogin(403)`：`i32 result | i32 port | char[50] ip | i32 user_key | u64 userGuid`
  - JSON 命令 `CGJsonCmd(505)`：`i32 cmdId | u32 jsonLen | json`
  - 回包 `GCJsonCmd(3)`：`i32 cmdId | u32 jsonLen | json | u32 pbLen | pb`
- 登录成功后主动推 `Msg.Login` protobuf（cmd id 取 `data/login_cmds.txt`）。
- 所有收包按十六进制 + 文本落日志；未知命令统一回 `data/replies.txt` 里的 default。

## 跑起来

双击 `run-server.bat`，或命令行：

```
target\release\stardust-mock.exe --advertise-host 10.0.2.2 --game-port 9100
```

启动后自动做两件事：

1. 读 `data/servers.txt` 区服注册表，把状态为 `open` 的区服全部拉起来；
2. 在 `http://127.0.0.1:8091/` 起管理后台（默认只监听本机）。

参数：

| 参数 | 含义 | 默认 |
|---|---|---|
| `--advertise-host` | 服务器列表里告诉客户端的地址 | 10.0.2.2 |
| `--game-port` / `--http-port` / `--update-port` | **只在第一次生成 `data/servers.txt` 时**决定区服 #1 的端口 | 9100 / 8090 / 8800 |
| `--bind` | 游戏与 HTTP 的监听地址 | 0.0.0.0 |
| `--login-cmd` | 推送 Login protobuf 用的 cmd id（`data/login_cmds.txt` 存在时以它为准） | 2 |
| `--admin-port` | 管理后台端口，0 = 关闭后台 | 8091 |
| `--admin-bind` | 管理后台监听地址 | 127.0.0.1 |
| `--data-dir` | 区服 #1 的存档目录 | data |
| `--default-reply` | 未知命令的兜底 JSON | {"result":0} |
| `--server-name` | 区服 #1 在服务器列表里的名字 | LocalServer |
| `--no-autostart` | 不自动启动注册表里标记为 open 的区服 | — |

> 端口参数只用于**第一次建表**。之后改端口要在后台「区服管理」里改，否则会被注册表覆盖。

## 多区服是怎么做的

同一个进程里，每个区服 = 一个 `Config` 实例 + 三个监听器 + 一个数据目录：

```
data/
  servers.txt            ← 区服注册表（后台读写）
  admins.txt             ← 管理员账号（用户名 \t 盐 \t SHA-256）
  characters.txt         ← 区服 #1 存档（沿用原有目录）
  replies.txt  pushes.txt  ...   ← 全服共享的夹具（可被区服目录覆盖）
  server_2/
    characters.txt       ← 区服 #2 自己的存档
  server_3/
    characters.txt
```

- **注册表**一行一个区服：`id \t 名称 \t 状态 \t 对外host \t 游戏端口 \t 登录端口 \t 更新端口 \t 备注`。
- **数据目录**由 id 推导，写不进注册表，避免后台把路径指到别处：
  #1 用 `data/`，其余用 `data/server_<id>/`。
- **夹具解析顺序**：`data/server_<id>/<文件名>` → `data/<文件名>`。
  所以调好的 `pushes.txt` / `replies.txt` 一套可以服务所有区服，需要单独调某个服就在它自己的目录里放一份。
- **启停**：后台点「启动」= 先绑定三个端口（绑定失败会直接报错到界面上），再各起一个轮询式 accept 线程；
  「停止」= 置停止标志，accept 线程与在线连接在 ~0.5 秒内退出，端口释放。
  状态字段（open/maintenance/closed）是运营意图，不落盘。
- **真实状态（运行中/异常/已停止）**：界面状态不是"启动过就一直绿"。每次刷新都做两类检查：
  ① 三个 accept 线程是否还活着（`JoinHandle::is_finished`）；② 本机对游戏/登录/更新三个端口做 TCP 探测。
  任一不满足就显示红色「异常」；线程全灭的实例会被自动清理并回落为「已停止」，不会误报运行中。
  列表里的「客户端连接」列显示 活跃/累计连接数与最后一次客户端连接时间；点「诊断」可以看端口探测、
  线程存活、对外地址可达性提示和最近日志——「客户端说无法联网」时先在这里分辨是服务器没在跑、
  端口探测失败，还是客户端地址/网络不可达。健康探测走空连接（收发 0 字节），不计入连接数、不写日志、不记来源。
- **存档并发**：游戏服和后台同进程写 `characters.txt`，统一走 `src/store.rs` 的锁内读改写，
  不会出现「后台封了人、玩家一登录封禁又没了」这种互相覆盖。
- **客户端看到的区服列表也来自这份注册表**：登录前的 `LoginInfoList` 按 `servers.txt` 逐行下发，
  `closed` 的行不下发、`maintenance` 的行带 `flag_maintain=1` 让客户端灰显；选服时
  `GotoServer&server_id=<id>` 返回该行的对外 host 与游戏端口。所以后台建一个服、点「启动」，
  客户端退回登录页就能看到并选进去，不用改任何夹具。（只有注册表为空时才退回
  `data/login_info_list.json` 那份单服夹具。）
- **在线热同步**：后台改完玩家数据不用等玩家重登——心跳（cmd 90003）会重读该账号在
  `characters.txt` 里的行，发现变了就顺着 90005 推一次 `Msg.AttrUpdateList`，客户端属性面板随即刷新；
  没变的行不会重复推。

## 后台

- 首次使用：打开 `http://127.0.0.1:8091/`，直接注册，第一个注册的账号就是管理员。
- 注册只在两种情况下可用：**本机访问**，或者管理员列表还是空的。已有管理员之后远程注册会被拒，
  避免把后台开在局域网上时被人自助开号。
- 会话 8 小时过期，token 存 `sessionStorage`。
- 改玩家数据只覆盖界面里填的字段，领地 / 部队 / 武将保持原样。
- `封禁` 目前只写存档标记（第 12 列）并在界面显示；客户端侧的封禁拦截需要先抓到拒绝登录的回包格式，尚未实现。

## 让客户端连过来

这个包 `minSdk 15 / targetSdk 14`、只有 `armeabi-v7a`：
Android 14 及以上会拒装，需要 Android 7~13 的 32 位环境（真机或带 ARM 转译的模拟器）。

三种接法：

1. **模拟器（推荐 10.0.2.2）**
   服务器 `--advertise-host 10.0.2.2`，客户端请求 `login.pinotnoirgames.com` 时指向 `10.0.2.2`。
   需要 root 改 `/system/etc/hosts`：
   ```
   10.0.2.2 login.pinotnoirgames.com update.pinotnoirgames.com payment.pinotnoirgames.com
   ```
2. **真机（同一局域网）**
   `--advertise-host <电脑局域网IP>`，hosts 改成该 IP。
3. **调试登录（127.0.0.1 + 端口转发）**
   客户端里如果出现调试登录入口，它连的是 `127.0.0.1`。
   用 `adb reverse tcp:9100 tcp:9100` 把手机上的 9100 转回电脑，不需要 root（端口待真机确认）。

多区服连法：每个区服在注册表里各写一行，`对外host` 填客户端能访问到的地址——
登录列表（LoginInfoList / GotoServer）完全由注册表实时生成，建完服客户端重登即可见；
只有注册表为空时才回退到 `data/login_info_list.json` / `data/serverlist.csv` 单服模板。

> 「UI 显示运行中但客户端说无法联网」按顺序排查：
> ① 后台该区服「诊断」里看端口探测是否为「通」（本机 127.0.0.1 能连上才算通）；
> ② 端口通但客户端仍连不上 —— `10.0.2.2` 只在模拟器 NAT 内可达；真机/桥接网络要换宿主机局域网 IP；
> ③ Windows 防火墙默认会拦截模拟器/手机的入站连接，需给 `stardust-mock.exe` 或 9100/8090/8800 加入站规则；
> ④ 模拟器 `/system/etc/hosts` 里 login/update/payment.pinotnoirgames.com 是否都指向 advertise host；
> ⑤ 诊断里「客户端连接」若显示"最后=从未"，说明客户端根本没连到本机，优先查 ③④；有记录则服务器侧是通的，问题在客户端到服务器的下行（回包/超时）。

## 想改回包

- `data/replies.txt`：一行 `<cmdId>=<json>`，`default=` 兜底。每次请求重新读，改完立即生效。
- `data/pushes.txt`：一行 `<触发cmd>=<推送cmd>:<json>`。每次收到触发命令就按顺序推一遍，同样热读。
  现在用它把城池/建筑/抽卡池/任务行/日志行推给客户端（`90003=90005:...`，90003 是心跳，30 秒一次）。
- 标题、正文这类字符串必须是合法 JSON 字符串（要带引号），否则客户端 `JSON.parse` 抛错，面板会卡住不显示。
- cmd 204 由 `src/logic.rs::mail_detail_reply` 动态回包，把请求里的邮件 id 原样带回去；回包第 7 个字段（source）必须是 0，非 0 时客户端取详情返回 undefined 直接抛错。
- `data/serverlist.csv`：覆盖服务器列表里那串 CSV，支持 `{host}` `{port}` `{name}` 占位符。
  默认：`1,{name},{host},{port},0,1,0,1`（id,名字,地址,端口,开服时间,新服,维护,推荐）。

## 已经跑通的游戏内功能

| 面板 | 数据来源 | 备注 |
|---|---|---|
| 主城/建筑 | `Tb_world_city` `Tb_user_city` `Tb_build` 推送 | 建筑等级直接决定贴图 |
| 英雄/技能 | `Tb_hero` `Tb_user_skill` 推送 | |
| 招募卡池列表 | `Tb_user_card_extract` 推送 | 五个卡池可见 |
| 抽卡（1次/全部招募） | cmd 301，`src/logic.rs::dispatch` | type=1 回 5 张，type=0 回 1 张；`heroIdu=0` 跳过已拥有卡查询 |
| 任务页 | `Tb_task` 推送 | 一行一个任务，`complete_amounts` 与 `DB_task.amounts` 按 `;` 对齐 |
| 系统消息-邮件 | cmd 202，`data/replies.txt` | 邮件行 `[标题,"",发送时间,已读,id,0,0,1,0,0]`，邮件类型 1 才进"邮件"页 |
| 邮件详情 | cmd 204，`src/logic.rs::mail_detail_reply` | 点开某封才请求；source 字段必须回 0 |
| 系统消息-日志 | `Tb_game_log` 推送 | `log_type` 要选语言包里没有 `@X1@` 占位符的文案（10/17/62/71/72） |
| 新手引导主链 | cmd 301/30/6/10/11/504/33 回包后推进 `UserData.guide` | 与客户端 `NewbiePhases` 对齐：占地 4/8/11/14、第 5 次出征 15、征兵（cmd 33）9→10；cmd 2 建号清空残留 lands/heroes/deploys，但**不要**清 name（cmd 3 `CREATE_ROLE_NAME` 已把昵称带进来） |
| 战报列表/详情 | cmd 10 / cmd 11 回包 | 地名、守军中文；详情 `report` 前两字符是 36 进制 battleId，正文需避开 `#` |
| 界面语言 | pb `AttrUser` field 37 = `zh` | 客户端 `UserData.setUserDataPb` 会把它写进 `Language.curLang`；缺失时回退 `en`（界面全英文） |
| 队伍拖拽换位 | cmd 32 `ARMY_SWITCH_HERO` | 请求 `[cityWid, armyIdB, posB, armyIdA, posA]`，`armyId=cityWid*10+队伍号`；同时刷两支 `AttrArmy` 行，`AttrHero.armyId` 也必须是 `cityWid*10+team`，否则客户端 `ArmySwapManager` 不重画拖拽界面 |
| 地块守军 | cmd 21 `GET_FIELD_INFO` / cmd 22 `GET_NPC_RECRUIT_INFO` + `src/land.rs` | 等级取自客户端 `TerainResourceData`（`data/terain_resource.txt`）；守军卡按地等级从 `GARRISON_TEAMS` 队伍池选，每卡兵力 `GARRISON_HP_PER_CARD` 直接取自原版 `DB_team_hero.troops`（Lv1 100 … Lv9 10000）。**军队数取客户端 `DB_army_count`**（`GARRISON_ARMY_COUNT`：Lv1-5 1 支、Lv6-9 2 支，即面板「守军强度 Lv.X xN」的 N）：满编总兵力 Lv1 100 … Lv5 9000、Lv6 33000 … Lv9 60000。多军地块每次出征**逐波各打一支、各出一条战报**（每波仍是 1~3 张卡，对齐详情阵型 3v3 面板）；攻方带伤进入下一波。战报 `defend*` 与地块详情同源；已占领地守军为 0。旧档里「3 张相同卡 + 兵力均分」的战报在 `read_battles` 里自动重建 |
| 地块资源加成 | `AttrUserRes.<R>FieldAdd` + `Tb_sys_world_res` 逐块行 | 产量抄自客户端 `DB_res_output.js`，按每块已占领地累加；资源明细面板「领地产量」直接读 FieldAdd，总产量 = 初始 150 + FieldAdd。`data/land_overides.txt` 可按 `wid=等级码` 覆盖地块种类（假服 wid 是自造编号，客户端地图上那块地显示的种类未必等于地形串在同一坐标的字符），改完重启生效；隔离自测实例没有此文件，回归用例始终按纯地形串计算 |
| 占领 / 免战 | cmd 6 `CONQUER_FIELD`，2008 第 6 字段 + `Tb_world_city.protect_end_time` | 占领**不附带免战**（`protect_end_time=0`）：客户端 `MapSelect_Round` 的扫荡分支（`Convert_OpType[4]`=rake）只要 `TerainData.getProtectEndTimeData(x,y) > serverTime` 就弹 `erorTable_218`「免战期间不能扫荡土地」，**没有归属判断**，已占地块带 protect 就永远扫不了。免战只来自真实来源（主城 48h 新手保护 = `born + PROTECT_TIME_BORN`、坚守）。**例外：AI 打地附带 `AI_CONQUER_PROTECT = 3600`（1 小时）免战**（`ai.rs` 的 `conquer_wid`），2008 packet[2] 第 7 字段与 `Tb_world_city.protect_end_time` 都会画免战盾牌 + 倒计时；AI 的地对玩家是「他人地」，扫荡/攻击被挡正是期望效果，所以只给 AI、不给真人。守军名用原版文本 `守军`（`Language_cn.js` 的 `shoujun`，英文 `Defender`；`ReportItem` 在 `npc!=0` 且 `defendName` 为空时也用这个 key 兜底）。原版**不把星级写进名字**：星级由客户端 `HeroCard.resetBaseInfo` 按 `DB_hero.quality+1` 画在卡面上（前 `advance` 个为金色进阶星），Lv1-5 全是 `quality=2` → 3 星，Lv6 起才出 4 星、Lv8 起 5 星，强度靠等级/兵力拉开的；假服的星级、等级、兵力、队伍池均照原版表，不作加强。旧档里残留的 `protect_end` 在登录时按 `data/migrations.txt` 的 `no_conquer_protect` 标记一次性清零 |

抽卡的本地门槛：`judgeCallCardCondition` 先比较卡池价格和 `getCallResNum`（金币，pb `AttrUserRes` field 25），
不够就只弹 Tips 不发包。`src/pb.rs` 里已给到 100000，改小了抽卡按钮会没反应。

还没做：cmd 304（快速招募）的回包——弹窗入口还没在实机里走过，没有可靠包结构前不猜。
另外抽完不会扣金币、也不会累加卡池 `used_count_*`（每次都能再抽，适合演示）。

## AI 玩家

- 开服配置：每个区服 `data/ai_plan.txt`（后台「AI 管理」页可改，改完重启该区服补号）。
  字段：`enabled / count / regions / strength(weak|normal|strong|mixed) /
  strong_ratio / normal_ratio / member_ratio / auto_guild / max_ai_per_region /
  tick_secs / seed / recharge_weak / recharge_normal / recharge_strong /
  night_ratio / land_diamond`。新建区服默认 20 个、1 州、混合强度、20% 会员；
  氦晶档位 600/1500/4000，夜猫子 20%，每地氦晶 20。
- AI 是**真实存档账号**（`ai_0001…`，uid 200001+），与真人共用 characters.txt，
  因此排行榜/公会成员/后台玩家列表都能看到；登录入口拒绝 `ai_` 前缀账号。
- 地图可见性：cmd 5 的请求是 [row_up,row_down,col_left,col_right] 视野矩形，
  服务端按该矩形下发 2008（同州其他角色的城/地 + 已占 NPC 城）和 90005 表行；
  客户端拖动镜头到任何地方都能看到同州玩家/AI。**不同州的坐标是两张地图**：
  要看 AI，AI 的 region 必须与角色所在州一致（data/ai_plan.txt 的 regions
  只影响新落地，已有 AI 需要改档迁移）。
- 成长：与真人**同一条路径、同一套数值**——氦晶抽卡（与 cmd 301 同一个卡池
  `HERO_POOL`，每次 300 氦晶）→ 地面事件（主城周围领地每 50s 刷经验箱/卡包/流寇/
  黑市，扫荡得经验，数值来自 `DB_field_event_exp`）→ 升级 → 打更硬的野地。
  没有「按档位直接升等级/送品质/魔改上限」这类捷径：AI 与真人共用 `heroexp.rs`
  的升级表和同一套抽卡/经验/冷却。卡池上限 12 张、阵上 3 队 × 3 张，哪队弱练哪队；
  新抽到的卡自动进编。氦晶来源 = 充值档位（开服一次，旧档升级后补发一次）+
  占地奖励 + 会员每日。
- 作息：普通 AI 06:00-24:00 活跃，`night_ratio` 比例的「夜猫子」延到次日 02:00；
  非活跃时段只低频 tick（240s）且不成长。正在打仗（最近 10 分钟有 PvP）时一律算在线。
- 公会：强档 AI 可建会（每州最多 1 个 AI 公会），其余优先入本州公会（含人类公会）；
  会长按「势力值 60% + 武勋 40%」任命 AI 成员为副会长/官员。会长每小时把同州
  最强的别家公会设为敌对。
- 联盟指令：AI 会长每 10 分钟按天下大势当前阶段选目标城，写入公会公告（cmd 128）、
  联盟频道（710/2100）并给每个成员发系统邮件；AI 成员读取公告/频道/邮件后执行。
  人类也可以用同格式下达指令（公告或联盟频道均可）：
  `[AI指令] v1 | type=attack_city | target=<wid 或 x,y> | time=+120`
  也接受「目标 546,683」「打城」这类宽松写法。
- NPC 城池：`data/npc_city.txt` 由 `_peek/gen_npc_cities.py` 从客户端
  DB_world_city 生成（3914 座，city_type 8/9，等级 = param%100）。攻城走普通
  cmd 6（需已入会），行军到期后逐波结算，破城后归伤害最高公会；归属/耐久在
  `data/npc_city_state.txt`，135 回 snappy pb 的城池列表。
  - 「守军强度」= **主力守军队数**（`DB_army_count[param].count`：Lv1/2 据点 2、
    Lv3..10 = 4/8/12/16/18/20/45/60），**不是兵力**；面板显示 `当前/满编`。
  - 每波编成 = **城防守军 1 队（先）+ 主力守军 1 队（后）**。城防是城墙常驻
    守军，每波满编重生（像可重生的怪，退出去进来还在），直到耐久拆完；主力
    灭一队少一队。
  - **一次出征逐波连打**：灭掉一队主力后下一波又遇到城防 + 主力；任一波打不动
    （攻方全灭 / 城防没灭 / 主力没灭）才收兵，留残局下次再来。每波一条战报。
  - **主力全灭后才开始扣耐久**（率土那套），耐久归零才占领；主力没清完时
    耐久一动不动。
- 天下大势：每州 1..13 阶段（`data/progress_state.txt`），条件简化为「本州已占
  城池数 >= 阶段目标」，871 返回该州状态、872 领奖。
- 敌对与反击（PvP）：
  - 只有**公会关系敌对（任一方向）**或**有 24h 仇怨**时才允许对玩家领地开战；
    人类 cmd 6 打他人领地也会走同一校验，未敌对直接拒绝（与客户端
    「目标土地不属于敌对方」一致）。
  - 结算：双方上阵卡各打一场 8 回合战斗，逐卡扣兵/重伤；攻方胜则领地易主；
    双方各落一条战报（守方视角是防守战报），并互发系统邮件。
  - AI 被玩家攻击后记 24h 仇怨，5 分钟节流内优先反击攻击者的领地；
    AI 公会会长每小时会把同州最强别家公会设为敌对，成员随后会主动打该公会
    成员的领地。
- 已知限制：守方的 `Tb_battle_report_defend` 表行还没有单独下发（当前用
  「交换攻守双方的一条普通战报 + 系统邮件」代替；该表在本版本客户端没有
  读取方）；`军团/集结`（907–921）与同盟邮件（210）客户端本身没有入口，
  指令只用公告 + 联盟频道 + 系统邮件。

## 公会申请与权限

- `111` 附近公会列表只列**其他**公会；`applyed` 字段表示「已申请」（决定按钮显示
  「申请」还是「取消申请」）。
- `106 UNION_APPLY` 只登记申请（`data/guild_applies.txt`），**不再直接入会**；
  `107` 取消申请。会长/副会长用 `104` 拉申请列表、`105 [[uid...],[0/1...]]`
  批准/拒绝，批准后才写入成员与 `user_guild.txt`。
- 已在公会时 `102` 建会 / `106` 申请都回 `[-1]`：客户端在已入会时本来就不显示
  「加入公会」页签，需要先 `109` 退会再申请。
- `100 UNION_OVERVIEW [guildId]`：`0` 或自己公会 → 完整信息（含公告、成员）；
  **其他公会 → 只回公开字段**（名字/等级/人数/州/势力/会长/申请开关），不带
  公告与成员明细，客户端据此打开「其他公会」面板而不是自己的内部面板。
  `103` 成员列表只回自己公会，非成员得到空列表。

## 自测脚本

- `tools/proto_test.py`：协议往返（450→403、501→Login 推送、505 未知命令兜底、空闲保活、心跳推送）。
- `tools/admin_smoke_test.py`：后台接口（登录注册、建服、端口冲突校验、启停、按区服路由的玩家改档、封禁）。
- `tools/guide_flow_test.py`：新手引导全流程回放（9110 / `data/server_2`），逐步核对 `guide` 推进，跑完还原存档。
- `tools/flow_test.py`：主流程回归（建号→登录→聊天→world view），默认连 19100、账号 88888；需临时移走 `data/servers.txt` 让实例按 CLI 端口起。
- `tools/lang_check.py`：抓登录 pb，确认 `AttrUser.language=zh` 已下发。
- `tools/fix_1114_test.py`：全量回归（默认 19100 隔离实例）。覆盖兵力/保护/多材料进阶/上阵进阶、设施倒计时队列、队伍拖拽 cmd 32、地块守军 cmd 21/22、逐块资源加成与战报守军同源；跑前需 `STARDUST_BUILD_SECS=3` 启动隔离实例，脚本会重写 `server/_selftest/data/characters.txt`，不碰正式存档。
- 脚本都假设服务端在跑，后台端口按脚本里的 `BASE` 改。
