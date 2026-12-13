"""S29：把 dispatch() 里的 625~629（结构化作戦任务五条）搬成 guild_task 调用。

从「结构化作戦任务扩展」注释块起，到 629 臂的收尾 `}` 止，整段替换。
逐块断言，命中错块就退出不写盘。
"""
import io

P = r"E:\f2\fanby\server\src\exec\dispatch.rs"
lines = io.open(P, encoding="utf-8").read().split("\n")

c = next(i for i, l in enumerate(lines) if "结构化作戦任务扩展" in l)
a = next(i for i, l in enumerate(lines) if l == "            625 => {")
d = next(i for i, l in enumerate(lines) if l == "            629 => {")
end = next(i for i in range(d, len(lines)) if lines[i] == "            }")
assert a > c and d > a and end > d
blk = "\n".join(lines[c:end + 1])
for probe in ("625 => {", "626 => {", "627 => {", "628 => {", "629 => {", "bind_fort", "army_eval::qualify"):
    assert probe in blk, probe
print(f"replace {c + 1}..{end + 1} = {end - c + 1} lines")

new = [
    "            // 结构化作戦任务 625 详情 / 626 报名 / 627 列表 / 628 取消 / 629 绑定",
    "            // → `exec/arms/guild_task.rs`（S29）。",
    "            625 => crate::exec::arms::guild_task::detail(user, &text),",
    "            626 => crate::exec::arms::guild_task::join_or_leave(user, &text),",
    "            627 => crate::exec::arms::guild_task::list(user),",
    "            628 => crate::exec::arms::guild_task::cancel(user, cfg, &text),",
    "            629 => crate::exec::arms::guild_task::bind(user, &text),",
]
lines[c:end + 1] = new
io.open(P, "w", encoding="utf-8", newline="").write("\n".join(lines))
print("ok, file now", len(lines), "lines")
