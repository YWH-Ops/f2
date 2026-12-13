"""S43：兜底臂 `_` → arms/fallback.rs。"""

import io

P = r"E:\f2\fanby\server\src\exec\dispatch.rs"

lines = io.open(P, encoding="utf-8").read().split("\n")

a = next(i for i, l in enumerate(lines) if l == "            _ => {")
end = next(i for i in range(a, len(lines)) if lines[i] == "            }")
blk = "\n".join(lines[a:end + 1])
for m in ["hero_skill_cmd", "replies_for"]:
    assert m in blk, m
print(f"_ : 臂 {a+1}..{end+1}")

lines[a:end + 1] = [
    "            // 兜底：武将/技能指令优先，其余走通用夹具 → `exec/arms/fallback.rs`（S43）。",
    "            _ => {",
    "                let (r, refresh) =",
    "                    crate::exec::arms::fallback::handle(cfg, user, cmd.cmd_id, &text);",
    "                if refresh { cx.refresh_attr = true; }",
    "                r",
    "            }",
]

io.open(P, "w", encoding="utf-8", newline="").write("\n".join(lines))
print("done")
