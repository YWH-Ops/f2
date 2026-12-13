"""S40：公会指令族 31 条 → arms/guild_cmd.rs（返回值 GuildOutcome）。

注意：上面三行注释属于 100|103 的 noop 臂，不能一起切。
"""

import io

P = r"E:\f2\fanby\server\src\exec\dispatch.rs"

lines = io.open(P, encoding="utf-8").read().split("\n")

a = next(
    i
    for i, l in enumerate(lines)
    if l.startswith("            102 | 101 | 106 | 108 | 109")
)
end = next(i for i in range(a, len(lines)) if lines[i] == "            }")
blk = "\n".join(lines[a:end + 1])
for m in ["json_reply", 'starts_with("[1")', "push_introductions", "resync_names", "2131"]:
    assert m in blk, m
print(f"guild: 臂 {a+1}..{end+1}")

lines[a:end + 1] = [
    "            // 公会指令族 31 条 → `exec/arms/guild_cmd.rs::handle`（S40）。",
    "            102 | 101 | 106 | 108 | 109 | 128 | 180 | 114 | 120 | 110 | 632 | 631 | 105 | 107",
    "            | 113 | 116 | 117 | 122 | 123 | 124 | 125 | 126 | 129 | 139 | 140 | 141 | 142 | 143",
    "            | 144 | 145 | 146 | 147 => {",
    "                let out = crate::exec::arms::guild_cmd::handle(cfg, user, cmd.cmd_id, &text);",
    "                if out.push_intros {",
    "                    push_introductions(cfg, shared, user.guild_id);",
    "                }",
    "                if out.resync_forts",
    "                    && crate::flow::fort::resync_names(&cfg.data_dir, user.guild_id) > 0",
    "                {",
    "                    broadcast_world(cfg, shared, user.region);",
    "                }",
    "                if out.refresh_attr {",
    "                    cx.refresh_attr = true;",
    "                }",
    "                if out.overview {",
    "                    push_guild_overview(cfg, shared, user.guild_id);",
    "                }",
    "                if out.relations {",
    "                    crate::exec::arms::guild_cmd::queue_relations(cfg, shared, user.guild_id, peer);",
    "                }",
    "                out.reply",
    "            }",
]

io.open(P, "w", encoding="utf-8", newline="").write("\n".join(lines))
print("done")
