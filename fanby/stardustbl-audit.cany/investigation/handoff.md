# Handoff

状态（2026-11-09 凌晨）：台账在 E:/fanby/stardustbl-audit.cany（静态分析至 fnd_20）；运行侧已在 MuMu 模拟器走通“冷启动→登录→建立势力→进入世界”。

## 静态结论（已入台账）
- 资源封装、签名、DEX、地图/UI 骨架见 fnd_1..fnd_19。
- TCP 线协议见 fnd_20：10 字节头（u16 小端 id | u32 保留 | u24 正文长 | u8 flags）+ 整包循环异或 "Pinot20161213"；包类 450/403/3/505。

## 运行侧已验证（2026-11-08/09，MuMu + adb reverse）
- 服务器：E:/fanby/server（Rust，零依赖），`target/release/stardust-mock.exe --advertise-host 127.0.0.1 --game-port 9100`；日志 server15.log 为当前实例。
- 设备：MuMu 127.0.0.1:16416，1080x1920；`export MSYS_NO_PATHCONV=1`；adb reverse tcp:9100。
- 完整首包集（每次干净登录一致）：cmd 3 ["Tester",false] → cmd 2 [10,0] → cmd 5 [1,17,1,16] → cmd 10 [[]] → 711 [] → 263 [] → 510 {} → 心跳 90003 每 30 s。服务端在 5 后推 2008/2007/90005，90003 后重推 90005。客户端只发这些，任务/英雄/技能/城池面板不发请求（纯本地渲染）。
- HUD 已补齐：attrUser 发 4/5/10/12/14/15/16/17/20/28/33/34/37/39；attrUserRes 发 24/25/26 + 四资源 2..10/11..19/27..35/36..44。关键坑：客户端 food 速率 = foodAdd - foodCost 且无守卫，foodCost 缺 field 4 → 食物 +NaN；声望由 renownCur/Max/Add/Time 计算，缺任一项 → NaN；landCount 缺 field 12 → undefined。
- 用户 id：服务端 logic.rs UserCtx.user_id = 10001；所有 Tb_* 行键必须用它（DbTableDesList 的 key_index：user_exercise=user_id，user_stuff/user_res=userid，user_city=city_wid）。
- ExerciseData：Db_exercise id 1..22；行需 {user_id:10001, cur_exercise_id:1, next_time:0}。DataChangeType REMOVE=1，写入用 2；90005 = [[state, "Tb_*", row], ...]。
- 零 JS 错误判据：/data/data/com.pinotnoirgames.stardustbl/files/js_err.txt 不存在（libcocos2djs.so 已打 JSError 钩子，原库需在收尾时还原）。

## 未完成 / 下一步
1) 城池/技能/英雄/任务面板为空：需要 Tb_user_city / build / 英雄等 DB 行，面板才会出实体；面板本身不发请求，只能靠 90005 推送灌数据。
2) 世界相机停在 X1/Y1 角落、大半屏黑：2008 推送 [[],[500,500,516,516],...] 未改变相机；需从客户端 2008/2007 处理器确认视图载荷结构（或在登录 PB 的 regionState/世界视图上补字段）。
3) 领地 max 来自 floor(getShowRenownNums()/100)；renownCur=1200 → 显示 12/100，max=0 → 领地 0/0，属客户端公式，非缺字段。
4) 收尾清理：还原原始 libcocos2djs.so、去掉多余的 adb reverse tcp:80、按需回滚 data/pushes.txt 的临时 90003→2008 行。

## 坑
1) targetSdk 14；只有 armeabi-v7a（MuMu houdini 可跑）。
2) run-server.bat 只写 ASCII。
3) 别对 0x80 类资源全长 RC4（只解前 128 字节）。
4) MSYS 下 taskkill //F 失效，用 PowerShell Stop-Process。
5) 服务端 data/replies.txt、pushes.txt 每次请求热加载，改数据不用重启；改 pb.rs 必须重启。
6) 冷启动后客户端会重走建号流程（服务端无持久化），点选顺序：进入游戏 (540,1570) → 安提普斯 (400,520) → 下一步 (880,1845) → 名称框 (540,785) → 建立势力 (540,1015) 两次。
