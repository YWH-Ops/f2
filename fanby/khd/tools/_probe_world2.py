import json

for t in ("world_join", "world_anchor", "village", "region_connection"):
    d = json.load(open(rf"E:\f2\fanby\khd\data\tables\{t}.tbl", encoding="utf-8"))
    print("=" * 70)
    print(t, "行数", len(d))
    if isinstance(d, dict):
        ks = list(d.keys())[:4]
        for k in ks:
            print(" ", k, "->", json.dumps(d[k], ensure_ascii=False)[:300])
    else:
        for r in d[:6]:
            print("  ", json.dumps(r, ensure_ascii=False)[:400])
