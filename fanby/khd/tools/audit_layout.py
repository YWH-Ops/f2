# -*- coding: utf-8 -*-
"""坐标换算审计：用预制体自带的 LeftMargin/BottomMargin（Studio 预计算值）
校验转换器的换算公式是否 1:1 还原。

    x_local  = pos.x - anchor.x * w            == LeftMargin
    y_bottom = pos.y - anchor.y * h            == BottomMargin
    godot_y  = parent_h - (pos.y + (1-anchor.y)*h)

用法： python audit_layout.py
"""
import json, glob, os

SRC = r'E:\f2\fanby\godot_export\04_ui'
TOL = 0.51


def num(d, k, dv=0.0):
    try:
        return float((d or {}).get(k, dv))
    except Exception:
        return float(dv)


def main():
    total = checked = 0
    bad = []
    for p in sorted(glob.glob(os.path.join(SRC, '*.json'))):
        if os.path.basename(p).startswith('_'):
            continue
        doc = json.load(open(p, encoding='utf-8'))
        root = doc.get('Content', {}).get('Content', {}).get('ObjectData') or {}
        parent_h = num(root.get('Size'), 'Y', 1136.0)

        def walk(o, ph, path):
            nonlocal total, checked
            for c in o.get('Children', []):
                total += 1
                pos, anc, sz = c.get('Position'), c.get('AnchorPoint'), c.get('Size')
                if not (pos and sz):
                    walk(c, num(sz, 'Y', 0.0), path)
                    continue
                ax, ay = num(anc, 'ScaleX'), num(anc, 'ScaleY')
                px, py = num(pos, 'X'), num(pos, 'Y')
                w, h = num(sz, 'X'), num(sz, 'Y')
                lm, bm = c.get('LeftMargin'), c.get('BottomMargin')
                if lm is not None and bm is not None:
                    checked += 1
                    dx = abs((px - ax * w) - float(lm))
                    dy = abs((py - ay * h) - float(bm))
                    if dx > TOL or dy > TOL:
                        bad.append([os.path.basename(p), path + '/' + (c.get('Name') or ''),
                                    round(dx, 2), round(dy, 2)])
                walk(c, h, path + '/' + (c.get('Name') or ''))
        walk(root, parent_h, '')
    print('节点总数=%d  带预计算边距的可校验节点=%d  换算偏差>%.2f 的=%d'
          % (total, checked, TOL, len(bad)))
    for b in bad[:20]:
        print('  ', b)


if __name__ == '__main__':
    main()
