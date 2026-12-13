"""S30：把 dispatch() 里的 30 / 31 / 32（部队编成）搬成 army 调用。

缩进 16 空格；30 与 31 之间夹着一段「ARMY_REMOVE_HERO_FROM_ARMY」注释，
31 与 32 之间夹着「ARMY_SWITCH_HERO」注释 —— 一并搬进模块文档。
每步断言内容，命中错块直接退出、不写盘。
"""
import io

P = r"E:\f2\fanby\server\src\exec\dispatch.rs"
lines = io.open(P, encoding="utf-8").read().split("\n")

a = next(i for i, l in enumerate(lines) if l == "                30 => {")
d = next(i for i, l in enumerate(lines) if l == "                31 => {")
e = next(i for i, l in enumerate(lines) if l == "                32 => {")
end30 = next(i for i in range(a, d) if lines[i] == "                }")
end31 = next(i for i in range(d, e) if lines[i] == "                }")
end32 = next(i for i in range(e, len(lines)) if lines[i] == "                }")

blk30 = "\n".join(lines[a:end30])
blk31 = "\n".join(lines[d:end31])
blk32 = "\n".join(lines[e:end32])
assert "ARMY_ADD_HERO_TO_ARMY" in blk30 and "fort_deploys.push" in blk30, blk30[:200]
assert "ARMY_REMOVE_HERO_FROM_ARMY" in blk31 and "removed=" in blk31, blk31[:200]
assert "switch rejected" in blk32 and "ARMY_SWITCH_HERO" in "\n".join(lines[max(0, e - 12):e]), blk32[:200]
print(f"30: {a+1}..{end30+1}  31: {d+1}..{end31+1}  32: {e+1}..{end32+1}  合计 {end32-a+1} 行")

new = [
    "                // 部队编成 30 上阵 / 31 下阵 / 32 拖拽换位 → `exec/arms/army.rs`（S30）。",
    "                30 => crate::exec::arms::army::add_hero(user, cfg, peer, &text, &mut cx),",
    "                31 => crate::exec::arms::army::remove_hero(user, cfg, peer, &text, &mut cx),",
    "                32 => crate::exec::arms::army::switch_hero(user, cfg, peer, &text, &mut cx),",
]
# 从 30 臂上方的注释行开始（若无注释就直接从 a 开始）
c = a
while lines[c - 1].strip().startswith("//"):
    c -= 1
lines[c:end32 + 1] = new
io.open(P, "w", encoding="utf-8", newline="").write("\n".join(lines))
print("ok, file now", len(lines), "lines")
