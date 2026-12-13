"""S28：把 dispatch() 里的 56|307 与 308 两条臂整体搬成 land_drop 调用。

按 16 空格缩进定位（这个文件里 16/12 两种缩进混用，不能按「首个 arm」猜）。
每步都断言命中块内容，命中错块直接退出、不写盘。
"""
import io

P = r"E:\f2\fanby\server\src\exec\dispatch.rs"
lines = io.open(P, encoding="utf-8").read().split("\n")

a = next(i for i, l in enumerate(lines) if l == "                56 | 307 => {")
c = a
while lines[c - 1].strip().startswith("//"):
    c -= 1
d = next(i for i in range(a, len(lines)) if lines[i].strip() == "308 => {")
end56 = next(i for i in range(a, d) if lines[i] == "                }")
end308 = next(i for i in range(d, len(lines)) if lines[i] == "                }")

blk56 = "\n".join(lines[a:end56])
blk308 = "\n".join(lines[d:end308])
assert "drop land START" in blk56 and "start_drop" in blk56, blk56[:200]
assert "drop land CANCEL" in blk308 and "cancel_drop" in blk308, blk308[:200]
print(f"56|307: {a + 1}..{end56 + 1}  308: {d + 1}..{end308 + 1}  连同注释段 {c + 1} 起")

new = [
    "                // 放弃领地 56|307 / 取消放弃 308 → `exec/arms/land_drop.rs`（S28）。",
    "                56 | 307 => crate::exec::arms::land_drop::start(user, cfg, peer, &text, &mut cx),",
    "                308 => crate::exec::arms::land_drop::cancel(user, cfg, peer, &text, &mut cx),",
]
lines[c:end308 + 1] = new
io.open(P, "w", encoding="utf-8", newline="").write("\n".join(lines))
print("ok, file now", len(lines), "lines")
