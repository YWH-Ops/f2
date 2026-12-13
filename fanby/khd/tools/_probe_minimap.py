import json

for t in ("client_mini_map_region", "region", "world_anchor"):
    d = json.load(open(rf"E:\f2\fanby\khd\data\tables\{t}.tbl", encoding="utf-8"))
    print("=" * 78)
    print(t, len(d))
    for r in d[:12]:
        print("  ", json.dumps(r, ensure_ascii=False))
