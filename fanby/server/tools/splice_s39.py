"""S39：821..=827 演武 → arms/exercise.rs；返回值改成「回包 + 待发包」。

注释回扫最多 1 行（S38 的教训）。
"""

import io

P = r"E:\f2\fanby\server\src\exec\dispatch.rs"


def load():
    return io.open(P, encoding="utf-8").read().split("\n")


def save(lines):
    io.open(P, "w", encoding="utf-8", newline="").write("\n".join(lines))


lines = load()
a = next(i for i, l in enumerate(lines) if l == "            821..=827 => {")
end = next(i for i in range(a, len(lines)) if lines[i] == "            }")
blk = "\n".join(lines[a:end + 1])
for m in ["exercise_cmd", "exercise_report_push", "encode_gc_json"]:
    assert m in blk, m
print(f"821..=827: 臂 {a+1}..{end+1}")

# 只回扫 1 行注释
c = a
if lines[c - 1].strip().startswith("//"):
    c -= 1

lines[c:end + 1] = [
    "            // 训练/演武命令族 821~827 → `exec/arms/exercise.rs`（S39）。",
    "            821..=827 => {",
    "                let (reply, pushes) =",
    "                    crate::exec::arms::exercise::cmd(user, cfg, cmd.cmd_id, peer, &text);",
    "                for p in pushes {",
    "                    send(s, peer, p)?;",
    "                }",
    "                reply",
    "            }",
]

save(lines)
print("done")
