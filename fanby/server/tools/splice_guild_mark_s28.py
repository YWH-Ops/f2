"""S28：把 dispatch() 里的公会标记四条臂（621|623、622、624）搬成 guild_mark 调用。

按 12 空格缩进定位（这批 arm 在文件后半段，缩进与前半段不同）。
逐块断言内容，命中错块直接退出、不写盘。
"""
import io

P = r"E:\f2\fanby\server\src\exec\dispatch.rs"
lines = io.open(P, encoding="utf-8").read().split("\n")

a = next(i for i, l in enumerate(lines) if l == "            621 | 623 => {")
c = a
while lines[c - 1].strip().startswith("//"):
    c -= 1
d = next(i for i in range(a, len(lines)) if lines[i].strip() == "622 => {")
end_a = next(i for i in range(a, d) if lines[i] == "            }")
end_622 = next(i for i in range(d, len(lines)) if lines[i] == "            }")
e = next(i for i in range(end_622, len(lines)) if lines[i].strip() == "624 => {")
f = e
while lines[f - 1].strip().startswith("//"):
    f -= 1
end_624 = next(i for i in range(e, len(lines)) if lines[i] == "            }")

blk_a = "\n".join(lines[a:end_a])
blk_622 = "\n".join(lines[d:end_622])
blk_624 = "\n".join(lines[e:end_624])
assert "guild_mark::add" in blk_a and "row_json_with_op" in blk_a, blk_a[:200]
assert "guild_mark::delete" in blk_622, blk_622[:200]
assert "set_new" in blk_624, blk_624[:200]
print(f"621|623 {a + 1}..{end_a + 1}  622 {d + 1}..{end_622 + 1}  624 {e + 1}..{end_624 + 1}")

new = [
    "            // 公会标记 621|623 增改 / 622 删除 / 624 清红点 → `exec/arms/guild_mark.rs`（S28）。",
    "            621 | 623 => crate::exec::arms::guild_mark::add_or_edit(",
    "                cmd.cmd_id, user, cfg, shared, peer, &text,",
    "            ),",
    "            622 => crate::exec::arms::guild_mark::delete(user, cfg, shared, peer, &text),",
    "            624 => crate::exec::arms::guild_mark::clear_notify(user, cfg, shared),",
]
lines[c:end_624 + 1] = new
io.open(P, "w", encoding="utf-8", newline="").write("\n".join(lines))
print("ok, file now", len(lines), "lines")
