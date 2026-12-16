# Checklist

- [x] `rg "crate::game" src/exec/arms` 输出为空
- [x] `python tools/layer_audit.py --gate` 输出 GREEN，`exec→game` ≤ 70，逆向依赖总量 ≤ 314
- [x] `tools/layer_audit.py` 含 `exec/arms` 硬规则，且能定位文件:行号
- [x] `cargo build --release` 0 error / 0 warning
- [x] `cargo test --release` 110 passed / 0 failed
- [x] `python tools/probe_all.py` 14 条全绿、exit=0
- [x] `cmd 6` 落地与拒绝分支回包不变，`cmd 21` 城池/资源地字段不变
- [x] `621/622/623/624` 回包与 `2121/2122` 推送不变；`625~629` 返回码不变
- [x] `202/204/208/211` 的邮件 id、已读与领取副作用不变
- [x] `750/751` 的 CD、次数上限与 `90005` 推送不变
- [x] `400/501/502/700/871/872/1001/821~827` 行为不变
- [x] `git diff --stat` 不包含 `data/`、协议常量或存档字段改动
- [x] `ARCH_LAYERS.md` 已记录 S48（迁移清单、计数变化、硬规则）
- [x] 未触碰 `exec/reply/*` 与 `game→logic` 的既有依赖（Non-goals）

## 验证命令

```powershell
cd E:\f2\fanby\server
& "$env:USERPROFILE\.cargo\bin\cargo.exe" build --release
& "$env:USERPROFILE\.cargo\bin\cargo.exe" test --release
python tools\probe_all.py
python tools\layer_audit.py --gate
```
