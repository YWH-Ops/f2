import sys

p = r"E:\f2\fanby\khd\ui\hud\main_hud.gd"
lines = open(p, encoding="utf-8").read().split("\n")
out = []
i = 0
removed = 0
canon = [
    "func _num(v: Variant) -> String:",
    "\tvar n := int(v)",
    "\tvar s := str(absi(n))",
    "\tvar o := \"\"",
    "\tvar c := 0",
    "\tfor i in range(s.length() - 1, -1, -1):",
    "\t\to = s[i] + o",
    "\t\tc += 1",
    "\t\tif c % 3 == 0 and i > 0:",
    "\t\t\to = \",\" + o",
    "\treturn (\"-\" if n < 0 else \"\") + o",
]
while i < len(lines):
    if lines[i].startswith("func _num("):
        removed += 1
        i += 1
        while i < len(lines):
            if lines[i].startswith("\t"):
                i += 1
                continue
            if lines[i].strip() == "":
                if i + 1 < len(lines) and lines[i + 1].startswith(("func ", "# ====")):
                    break
                i += 1
                continue
            break
        continue
    out.append(lines[i])
    i += 1
while out and out[-1].strip() == "":
    out.pop()
out += ["", ""] + canon + [""]
open(p, "w", encoding="utf-8", newline="\n").write("\n".join(out))
print("removed", removed, "kept", sum(1 for l in out if l.startswith("func _num(")), "lines", len(out))
