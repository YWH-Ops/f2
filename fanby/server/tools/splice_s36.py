"""S36：53/54/55 前线要塞 → exec/arms/fort.rs。"""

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
    "            53 => {",
    "            ",
    ["FORT_COST", "flow::fort::build", "broadcast_world"],
)
print(f"53: 注释 {c+1} 起, 臂 {a+1}..{end+1}")
lines[c:end + 1] = [
    "            // 前线要塞 53 建造 / 54 拆除 / 55 取消建造 → `exec/arms/fort.rs`（S36）。",
    "            53 => crate::exec::arms::fort::build(cfg, shared, user, peer, &text),",
]

c, a, end = locate(lines, "            54 => {", "            ", ["fort::remove"])
print(f"54: 臂 {a+1}..{end+1}")
lines[c:end + 1] = [
    "            54 => crate::exec::arms::fort::remove(cfg, shared, user, peer, &text),",
]

c, a, end = locate(lines, "            55 => {", "            ", ["fort::cancel"])
print(f"55: 臂 {a+1}..{end+1}")
lines[c:end + 1] = [
    "            55 => crate::exec::arms::fort::cancel(cfg, shared, user, peer, &text),",
]

save(lines)
print("done")
