"""Dump DB_hero_level rows: id range, exp=6 rows, and last rows."""
import sys

sys.path.insert(0, r"E:\f2\fanby\_peek")
from parse_db import parse

rows = parse(r"E:\f2\fanby\_peek\decrypted\b37babebb7d4\114602i232x742A120s34690N035t9681758K7803S34.dis")
ids = [r["quality_level_id"] for r in rows]
print("rows:", len(rows), "id range:", min(ids), "-", max(ids), "unique:", len(set(ids)))
# any duplicates?
from collections import Counter
dup = [k for k, c in Counter(ids).items() if c > 1]
print("dups:", len(dup), dup[:5])
six = [r for r in rows if r.get("exp") == 6]
print("exp==6 rows:", six[:8])
# per 50-id band first row exp
for band in range(0, 7):
    b = [r for r in rows if band * 50 < r["quality_level_id"] <= (band + 1) * 50]
    if b:
        print("band", band * 50 + 1, "-", (band + 1) * 50, "n=", len(b), "id1 exp=", b[0]["exp"], "l50 exp=", b[-1]["exp"], "total50=", b[-1]["total_exp"])
