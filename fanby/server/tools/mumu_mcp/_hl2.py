import sys

sys.path.insert(0, r"E:\f2\fanby\_peek")
from parse_db import parse

rows = parse(r"E:\f2\fanby\_peek\decrypted\b37babebb7d4\114602i232x742A120s34690N035t9681758K7803S34.dis")
pts = {}
for r in rows:
    if r["quality_level_id"] <= 60:
        pts[r["quality_level_id"]] = (r["exp"], r["point_male"], r["point_female"], r["total_exp"], r["total_point_male"], r["total_point_female"])
for k in sorted(pts)[:55]:
    print(k, pts[k])
