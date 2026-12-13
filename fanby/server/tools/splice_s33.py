"""S33：33|37 开始征兵与 35 取消征兵 → exec/arms/conscript.rs。"""

import io

P = r"E:\f2\fanby\server\src\exec\dispatch.rs"


def load():
    return io.open(P, encoding="utf-8").read().split("\n")


def save(lines):
    io.open(P, "w", encoding="utf-8", newline="").write("\n".join(lines))


def locate(lines, head, indent, markers):
    a = next(i for i, l in enumerate(lines) if l == head)
    end = next(i for i in range(a, len(lines)) if lines[i] == indent + "}")
    blk = "\n".join(lines[a:end + 1])
    for m in markers:
        assert m in blk, (head, m)
    c = a
    while lines[c - 1].strip().startswith("//"):
        c -= 1
    return c, a, end


lines = load()

c, a, end = locate(
    lines,
    "            33 | 37 => {",
    "            ",
    ["json_conscript_reqs", "start_conscript", "ARMY_RECRUIT ok="],
)
print(f"33|37: 注释 {c+1} 起, 臂 {a+1}..{end+1}")
lines[c:end + 1] = [
    "            // 征兵 33 ARMY_RECRUIT / 37 ARMY_RECRUIT_BATCH → `exec/arms/conscript.rs`（S33）。",
    "            33 | 37 => {",
    "                let (r, refresh) = crate::exec::arms::conscript::start(user, cfg, peer, &text);",
    "                if refresh { cx.refresh_attr = true; }",
    "                r",
    "            }",
]

c, a, end = locate(lines, "            35 => {", "            ", ["cancel_conscript"])
print(f"35: 注释 {c+1} 起, 臂 {a+1}..{end+1}")
lines[c:end + 1] = [
    "            // 取消征兵 35 → `exec/arms/conscript.rs`（S33）。",
    "            35 => {",
    "                let (r, refresh) = crate::exec::arms::conscript::cancel(user, cfg, peer);",
    "                if refresh { cx.refresh_attr = true; }",
    "                r",
    "            }",
]

save(lines)
print("done")
