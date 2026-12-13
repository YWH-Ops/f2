# Plan

1. [done] 恢复台账与目标 — 已从 revision 10 接上
2. [done] 包内清单：CRC、追加字节、嵌套归档 — 2228 条目 CRC 全通过、0 追加字节、0 嵌套容器
3. [done] v1 签名摘要链逐条核对 — 2213 条目摘要一致 + SF→MF 绑定 + RSA 验签成功
4. [done] DEX 类名定位内购与破解相关类 — 7932 类全为官方命名，无注入
5. [blocked] 可疑类的方法与字节码细看 — 类名层面无候选，且本机无 jadx/apktool；DEX 层已排除
6. [done] 脚本层 .jsc 定位单机化开关 — 常量表成对本地/线上地址 + LOCAL_BUILD/ENABLE_GM/ENABLE_DEBUG_LOGIN
7. [done] 结论入台账并更新报告 — fnd_5..fnd_13 与未知项已写入
8. [done] 定位资源封装的加载/解密代码 — libcocos2djs.so 里 rc4TextureBuffer 0x90601c / rc4DocumentBuffer 0x905c80 / av_rc4_init 0x90a7ac / encFilePath 0x906560 / encShortFilePath 0x906b80 / getGameEncFilePath 0x908130
9. [done] 提取封装算法与密钥 — 3 字节魔数 + RC4（纹理/jsc 只加密前 128 字节，文档全加密再套 zlib），密钥=文件名偶数位下标 10 字节；194/194 PNG、200/200 JSON 已知明文校验通过（fnd_14、fnd_15）
10. [done] 离线还原并展示 UI/地图图 — 1554 个封装文件解出，270 张 CocosStudio 界面合成、图片引用命中 2146/2221=96.6%，画廊 E:/fanmbianyi/ui_preview/index.html（fnd_16）
11. [blocked] 逻辑名↔随机名映射 — 目录名与文件名的算法结构已还原，但被哈希的输入字符串拼写在 10 万余候选里 0 命中；603 张单图仍挂不上逻辑名（fnd_17、unk_0860d8eab62bcd0b）
12. [done] 复核 0x80 类封装的加密覆盖范围 — getEncodeBuffer 0x9062c8 反汇编确认 0x80 → rc4TextureBuffer，后者 cmp #0x80、movhs 取 min(len,128)；新证据 ev_2c367bad
13. [done] 按规则重解并逐张解码复核 — 1543 个封装文件重解：194 PNG + 458 JPG 用图片库逐张完整解码（0 坏图），270 JSON + 50 plist 可解析，571 jsc 头部正确
14. [done] 更新目标路径与交接 — brief 目标改为 E:/fanby 的 APK；E:/fanmbianyi 的旧副本保留不动
15. [done] 还原 TCP 线协议与登录/JSON 载荷布局（本轮） — 10 字节头 + 13 字节循环异或（fnd_20）；包类 450/403/3/505 与 CLAskLogin/LCRetCharLogin/CG·GCJsonCmd 布局来自本地静态反汇编，模拟客户端按此编码往返成功
16. [done] 用 Rust 写零依赖模拟服务器并自测（本轮） — E:/fanby/server：HTTP 登录/更新 + TCP 游戏服；fake_client 往返、HTTP 服务器列表、pb 登录包字段全部核对通过
17. [done] MuMu 模拟器验证首包（用户已授权运行） — 480x800 视口 1080x1920，adb reverse tcp:9100；冷启动→进入游戏→选州→取名→建立势力→进入世界，全程 0 条 JS 错误（js_err.txt 不存在）
18. [done] 补齐主界面 HUD 数据 — attrUser 补 landCount 12 / renownAdd 14 / renownCur 15 / renownMax 16 / renownTime 17；attrUserRes 补 foodCost 4（客户端 foodAdd-foodCost 无守卫，缺失即 NaN）与各资源 add/time；HUD 显示 领地 0/0、声望 12/100、四资源 +100 5000/100K
19. [done] 修复 ExerciseData undefined 链 — 行键必须是服务端 user_id=10001，且需 cur_exercise_id=1；通过 90005 推送重放 Tb_user_exercise
20. [todo] 城池/世界内容仍空 — 城市网格、技能/英雄列表、任务面板均无数据；世界相机停在 X1/Y1 角落（2008 推送坐标未生效），需要 Tb_user_city/build 行与正确的地图视图载荷
