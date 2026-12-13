import io
p = r"E:\f2\fanby\server\src\exec\dispatch.rs"
lines = io.open(p, encoding="utf-8").read().split("\n")
starts = [i for i, l in enumerate(lines) if l == "                6 => {"]
assert len(starts) == 1, starts
a = starts[0]
end = None
for i in range(a + 1, len(lines)):
    if lines[i] == "                }":
        end = i
        break
assert end, "no closing brace"
body = lines[a:end + 1]
print("arm lines:", len(body), "from", a + 1, "to", end + 1)
assert any("land_owner" in l for l in body) and any("cx.conquer_denied" in l for l in body), "wrong block"
new = [
    "                // CONQUER_FIELD_CMD(6) → `exec/arms/conquer.rs`（S27）。",
    "                6 => crate::exec::arms::conquer_field(user, cfg, peer, &text, &mut cx),",
]
lines[a:end + 1] = new
io.open(p, "w", encoding="utf-8", newline="").write("\n".join(lines))
print("replaced; file now", len(lines), "lines")
