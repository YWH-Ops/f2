# -*- coding: utf-8 -*-
"""Cocos Studio 3.10 预制体(JSON) → Godot .tscn

坐标换算（Cocos 左下原点 + AnchorPoint → Godot 左上原点）：
    x = pos.x - anchor.x * w
    y = parent_h - (pos.y + (1 - anchor.y) * h)

资源解析优先级：
    FileData.Plist 非空 -> 图集帧（用 plist 里的帧名校验命中哪个 atlas 目录）
    FileData.Type=Normal -> 散图（按预制体节点尺寸做唯一命中）
    解析不到 -> 透明占位 + 记报告（不静默编造）

用法：
    python prefab2tscn.py                     # 转换全部 270 个
    python prefab2tscn.py MainBtmInterface    # 只转指定面板（按 Name）
"""
import os, sys, json, glob, csv, re
from collections import defaultdict

ROOT = r'E:\f2\fanby\khd'
SRC_UI = r'E:\f2\fanby\godot_export\04_ui'
OUT_DIR = os.path.join(ROOT, 'scenes', 'panel')
ATLAS_DIR = os.path.join(ROOT, 'assets', 'ui', 'atlas')
LOOSE_DIR = os.path.join(ROOT, 'assets', 'ui', 'loose')
REPORT = os.path.join(OUT_DIR, '_convert_report.csv')

DEFAULT_DESIGN = (640.0, 1136.0)

# 预览模式：解不出的贴图用“品红底 + 逻辑路径文字”占位，方便逐面板看缺什么。
PLACEHOLDER = ('--placeholders' in sys.argv)
_ph_id = [0]
MISS_LOG = defaultdict(lambda: {'prefabs': set(), 'size': set(), 'plist': set()})


def num(d, k, dv=0.0):
    v = (d or {}).get(k, dv)
    try:
        return float(v)
    except Exception:
        return float(dv)


def color_of(c, alpha=255):
    c = c or {}
    r = float(c.get('R', 255)) / 255.0
    g = float(c.get('G', 255)) / 255.0
    b = float(c.get('B', 255)) / 255.0
    a = float(alpha) / 255.0
    return 'Color(%.4g, %.4g, %.4g, %.4g)' % (r, g, b, a)


def safe_name(s):
    s = re.sub(r'[.:@/"%\\]', '_', s or 'Node')
    return s if s else 'Node'


class Converter:
    def __init__(self):
        self.frame_index = defaultdict(list)   # frame png 名 -> [(atlas, 文件名)]
        for d in sorted(glob.glob(os.path.join(ATLAS_DIR, '*'))):
            if not os.path.isdir(d):
                continue
            atlas = os.path.basename(d)
            aj = os.path.join(d, '_atlas.json')
            names = []
            if os.path.isfile(aj):
                j = json.load(open(aj, encoding='utf-8'))
                names = [k[:-4] if k.lower().endswith('.png') else k for k in j['frames'].keys()]
            else:
                names = [os.path.splitext(f)[0] for f in os.listdir(d) if f.lower().endswith('.png')]
            for n in names:
                self.frame_index[n].append(atlas)
        self.loose_by_size = defaultdict(list)   # (ext,w,h) -> 路径
        for g in ('png', 'jpg'):
            d = os.path.join(LOOSE_DIR, g)
            if not os.path.isdir(d):
                continue
            for f in os.listdir(d):
                if not f.lower().endswith('.' + g):
                    continue
                p = os.path.join(d, f)
                try:
                    from PIL import Image
                    with Image.open(p) as im:
                        self.loose_by_size[(g, im.size[0], im.size[1])].append(p)
                except Exception:
                    pass
        self.plist_dir = {}      # Plist 逻辑路径 -> atlas 目录名
        self.stats = defaultdict(int)
        self.problems = []
        self.frame_index = {k: v for k, v in self.frame_index.items()}

    # ---------- 资源解析 ----------
    def resolve_plist_map(self, prefabs):
        """用"该 plist 引用的所有帧名都能在同一 atlas 目录里找到"来判定 plist -> atlas 目录。"""
        refs = defaultdict(set)
        for p in prefabs:
            d = json.load(open(p, encoding='utf-8'))

            def walk(o):
                if isinstance(o, dict):
                    fd = o.get('FileData') or o.get('NormalFileData') or o.get('ImageFileData')
                    if isinstance(fd, dict) and fd.get('Plist') and fd.get('Path'):
                        refs[fd['Plist']].add(os.path.splitext(os.path.basename(fd['Path']))[0])
                    for k in ('PressedFileData', 'DisabledFileData', 'NormalBackFileData',
                              'PressedBackFileData', 'DisableBackFileData', 'NodeNormalFileData',
                              'ProgressBarData', 'BallNormalData'):
                        f2 = o.get(k)
                        if isinstance(f2, dict) and f2.get('Plist') and f2.get('Path'):
                            refs[f2['Plist']].add(os.path.splitext(os.path.basename(f2['Path']))[0])
                    for v in o.values():
                        walk(v)
                elif isinstance(o, list):
                    for v in o:
                        walk(v)
            walk(d)
        # 每个 atlas 目录的帧集合
        atlas_frames = {}
        for atlas in os.listdir(ATLAS_DIR):
            d = os.path.join(ATLAS_DIR, atlas)
            if os.path.isdir(d):
                atlas_frames[atlas] = set(os.path.splitext(f)[0] for f in os.listdir(d)
                                          if f.lower().endswith('.png'))
        for plist, frames in refs.items():
            best, best_hit = None, -1
            for atlas, have in atlas_frames.items():
                hit = len(frames & have)
                if hit > best_hit:
                    best, best_hit = atlas, hit
            if best_hit > 0:
                self.plist_dir[plist] = best
        return len(self.plist_dir)

    def tex(self, fd, size, tag=''):
        """返回 (res_path 或 None, 说明)"""
        if not isinstance(fd, dict):
            return None, 'no-filedata'
        typ = fd.get('Type') or ''
        path = fd.get('Path') or ''
        plist = fd.get('Plist') or ''
        if typ == 'PlistSubImage' and path:
            frame = os.path.splitext(os.path.basename(path))[0]
            atlas = self.plist_dir.get(plist)
            cands = self.frame_index.get(frame, [])
            if atlas and atlas in cands:
                return 'res://assets/ui/atlas/%s/%s.png' % (atlas, frame), 'atlas'
            if len(cands) == 1:
                self.stats['atlas_fallback'] += 1
                return 'res://assets/ui/atlas/%s/%s.png' % (cands[0], frame), 'atlas-guess'
            self.problems.append([tag, 'atlas-miss', '%s | %s' % (plist, frame)])
            return None, 'atlas-miss'
        if typ in ('Normal', 'Default') and path:
            ext = os.path.splitext(path)[1].lower().lstrip('.')
            if ext in ('png', 'jpg'):
                w, h = int(round(size[0])), int(round(size[1]))
                hits = self.loose_by_size.get((ext, w, h), [])
                if len(hits) == 1:
                    rel = os.path.relpath(hits[0], ROOT).replace('\\', '/')
                    return 'res://' + rel, 'loose'
                self.stats['loose_miss'] += 1
                self.problems.append([tag, 'loose-miss' if not hits else 'loose-ambiguous', path])
            else:
                self.problems.append([tag, 'default-builtin', path])
            return None, 'loose-miss'
        return None, 'unknown'

    # ---------- 主转换 ----------
    def convert(self, prefab_path, out_path):
        doc = json.load(open(prefab_path, encoding='utf-8'))
        name = doc.get('Name') or os.path.splitext(os.path.basename(prefab_path))[0]
        cont = doc.get('Content', {}).get('Content', {})
        root_od = cont.get('ObjectData') or {}
        rw = num(root_od.get('Size'), 'X', DEFAULT_DESIGN[0])
        rh = num(root_od.get('Size'), 'Y', DEFAULT_DESIGN[1])
        self.stats['prefabs'] += 1

        ext = []       # [gd 行]
        sub = []       # [gd 行]
        body = []      # [gd 行]
        tex_cache = {}
        nid = [0]

        def add_tex(res_path):
            if res_path in tex_cache:
                return tex_cache[res_path]
            nid[0] += 1
            i = 't%d' % nid[0]
            tex_cache[res_path] = i
            ext.append('[ext_resource type="Texture2D" path="%s" id="%s"]' % (res_path, i))
            return i

        def node_common(od, indent_parent_h, node_name):
            pos = od.get('Position') or {}
            anc = od.get('AnchorPoint') or {}
            sz = od.get('Size') or {}
            ax = num(anc, 'ScaleX', 0.0)
            ay = num(anc, 'ScaleY', 0.0)
            px, py = num(pos, 'X'), num(pos, 'Y')
            w, h = num(sz, 'X'), num(sz, 'Y')
            x = px - ax * w
            y = indent_parent_h - (py + (1.0 - ay) * h)
            sc = od.get('Scale') or {}
            return dict(x=x, y=y, w=w, h=h,
                        sx=num(sc, 'ScaleX', 1.0), sy=num(sc, 'ScaleY', 1.0),
                        rot=-num(od, 'Rotation', 0.0),
                        alpha=int(num(od, 'Alpha', 255)),
                        name=safe_name(node_name),
                        clip=bool(od.get('ClipAble', False)))

        def emit(od, parent_path, parent_h, used_names):
            ctype = od.get('ctype') or ''
            nm = safe_name(od.get('Name') or ctype)
            base, k = nm, 1
            while nm in used_names:
                k += 1
                nm = '%s_%d' % (base, k)
            used_names.add(nm)
            g = node_common(od, parent_h, nm)
            tag = '%s/%s' % (name, nm)
            lines = []
            children = od.get('Children') or []
            child_parent_h = g['h']

            def head(gtype):
                lines.append('[node name="%s" type="%s" parent="%s"]' % (g['name'], gtype, parent_path))
                lines.append('layout_mode = 0')
                lines.append('offset_left = %.1f' % g['x'])
                lines.append('offset_top = %.1f' % g['y'])
                lines.append('offset_right = %.1f' % (g['x'] + g['w']))
                lines.append('offset_bottom = %.1f' % (g['y'] + g['h']))
                if abs(g['sx'] - 1.0) > 1e-6 or abs(g['sy'] - 1.0) > 1e-6:
                    lines.append('scale = Vector2(%.4f, %.4f)' % (g['sx'], g['sy']))
                if abs(g['rot']) > 1e-6:
                    lines.append('rotation = %.6f' % (g['rot'] * 3.141592653589793 / 180.0))
                if g['alpha'] < 255:
                    lines.append('modulate = Color(1, 1, 1, %.4g)' % (g['alpha'] / 255.0))
                if not od.get('Visible', True):
                    lines.append('visible = false')
                if g['clip']:
                    lines.append('clip_contents = true')

            if ctype in ('LayerObjectData', 'SingleNodeObjectData', '') or 'button' in nm.lower():
                head('Control')

            elif ctype == 'PanelObjectData':
                head('Control')
                # ComboBoxIndex 是 Studio 的“背景色模式”：缺省 0=无。
                # 只有模式>=1 且 alpha>0 才真的画背景（全工程仅 26 个节点满足）。
                ba = int(num(od, 'BackColorAlpha', 0))
                combo = int(num(od, 'ComboBoxIndex', 0))
                if ba > 0 and combo >= 1:
                    c = od.get('SingleColor') or od.get('FirstColor') or {}
                    self.stats['panel_bg'] += 1
                    lines.append('')
                    lines.append('[node name="Bg" type="ColorRect" parent="%s"]' % (
                        g['name'] if parent_path == '.' else '%s/%s' % (parent_path, g['name'])))
                    lines.append('layout_mode = 1')
                    lines.append('anchors_preset = 15')
                    lines.append('anchor_right = 1.0')
                    lines.append('anchor_bottom = 1.0')
                    lines.append('color = %s' % color_of(c, ba))

            elif ctype == 'ImageViewObjectData' or ctype == 'SpriteObjectData':
                fd = od.get('FileData') or {}
                res, how = self.tex(fd, (g['w'], g['h']), tag)
                self.stats['image_' + how] += 1
                if res is None:
                    lp = (fd.get('Path') or fd.get('Plist') or '?')
                    key = lp
                    MISS_LOG[key]['prefabs'].add(name)
                    MISS_LOG[key]['size'].add('%dx%d' % (round(g['w']), round(g['h'])))
                    if fd.get('Plist'):
                        MISS_LOG[key]['plist'].add(fd['Plist'])
                if res is None and PLACEHOLDER:
                    head('Control')
                    cp = g['name'] if parent_path == '.' else '%s/%s' % (parent_path, g['name'])
                    lines.append('')
                    lines.append('[node name="PH" type="ColorRect" parent="%s"]' % cp)
                    lines.append('layout_mode = 1')
                    lines.append('anchors_preset = 15')
                    lines.append('anchor_right = 1.0')
                    lines.append('anchor_bottom = 1.0')
                    lines.append('color = Color(1, 0.15, 0.85, 0.28)')
                    lines.append('')
                    lines.append('[node name="Hint" type="Label" parent="%s"]' % cp)
                    lines.append('layout_mode = 1')
                    lines.append('anchors_preset = 15')
                    lines.append('anchor_right = 1.0')
                    lines.append('anchor_bottom = 1.0')
                    lines.append('text = %s' % json.dumps(
                        '%s | %s' % (os.path.basename(lp), fd.get('Type') or ''), ensure_ascii=False))
                    lines.append('theme_override_font_sizes/font_size = 10')
                    lines.append('theme_override_colors/font_color = Color(1, 1, 0, 1)')
                    lines.append('horizontal_alignment = 1')
                    lines.append('vertical_alignment = 1')
                    lines.append('autowrap_mode = 2')
                elif od.get('Scale9Enable') and res:
                    head('NinePatchRect')
                    i = add_tex(res)
                    lines.append('texture = ExtResource("%s")' % i)
                    lines.append('patch_margin_left = %d' % int(num(od, 'Scale9OriginX', 0)))
                    lines.append('patch_margin_top = %d' % int(num(od, 'Scale9OriginY', 0)))
                    lines.append('patch_margin_right = %d' % int(num(od, 'Scale9Width', 0)))
                    lines.append('patch_margin_bottom = %d' % int(num(od, 'Scale9Height', 0)))
                else:
                    head('TextureRect')
                    if res:
                        lines.append('texture = ExtResource("%s")' % add_tex(res))
                    lines.append('expand_mode = 1')
                    lines.append('stretch_mode = 0')

            elif ctype == 'TextObjectData':
                head('Label')
                txt = od.get('LabelText') or ''
                lines.append('text = %s' % json.dumps(txt, ensure_ascii=False))
                lines.append('theme_override_font_sizes/font_size = %d' % int(num(od, 'FontSize', 20)))
                lines.append('theme_override_colors/font_color = %s' % color_of(od.get('CColor')))
                lines.append('horizontal_alignment = %d' % self._halign(od))
                lines.append('vertical_alignment = %d' % self._valign(od))
                lines.append('autowrap_mode = 0')
                if od.get('OutlineColor') and od.get('OutlineEnabled'):
                    lines.append('theme_override_constants/outline_size = %d' % int(num(od, 'OutlineSize', 2)))

            elif ctype == 'ButtonObjectData':
                head('Button')
                normal_res, _ = self.tex(od.get('NormalFileData'), (g['w'], g['h']), tag + ':normal')
                for key, st in (('NormalFileData', 'normal'), ('PressedFileData', 'pressed'),
                                ('DisabledFileData', 'disabled')):
                    res, how = self.tex(od.get(key), (g['w'], g['h']), tag + ':' + st)
                    if not res and st != 'normal' and normal_res:
                        # Studio 内置占位图（Default/Button_Disable.png）在包里不存在，退化为常态样式
                        res = normal_res
                    if not res:
                        continue
                    self.stats['button_tex'] += 1
                    nid[0] += 1
                    sid = 'SB_%d' % nid[0]
                    parts = ['[sub_resource type="StyleBoxTexture" id="%s"]' % sid,
                             'texture = ExtResource("%s")' % add_tex(res)]
                    if od.get('Scale9Enable'):
                        parts += ['texture_margin_left = %d' % int(num(od, 'Scale9OriginX', 0)),
                                  'texture_margin_top = %d' % int(num(od, 'Scale9OriginY', 0)),
                                  'texture_margin_right = %d' % int(num(od, 'Scale9Width', 0)),
                                  'texture_margin_bottom = %d' % int(num(od, 'Scale9Height', 0))]
                    sub.extend(parts)
                    lines.append('theme_override_styles/%s = SubResource("%s")' % (st, sid))
                txt = od.get('ButtonText') or ''
                if txt:
                    lines.append('text = %s' % json.dumps(txt, ensure_ascii=False))
                    lines.append('theme_override_font_sizes/font_size = %d' % int(num(od, 'FontSize', 20)))
                    lines.append('theme_override_colors/font_color = %s' % color_of(od.get('TextColor')))

            elif ctype == 'ScrollViewObjectData':
                head('ScrollContainer')
                lines.append('horizontal_scroll_mode = %d' % (0 if (od.get('ScrollDirectionType') == 'Vertical') else 2))
                inner = od.get('InnerNodeSize') or {}
                iw = num(inner, 'Width', g['w'])
                ih = num(inner, 'Height', g['h'])
                lines.append('')
                lines.append('[node name="Inner" type="Control" parent="%s"]' % (
                    g['name'] if parent_path == '.' else '%s/%s' % (parent_path, g['name'])))
                lines.append('layout_mode = 2')
                lines.append('custom_minimum_size = Vector2(%.1f, %.1f)' % (iw, ih))
                child_parent_h = ih
                res, how = self.tex(od.get('FileData'), (g['w'], g['h']), tag)
                if res:
                    lines.append('')
                    lines.append('[node name="Bg" type="TextureRect" parent="%s/Inner"]' % (
                        g['name'] if parent_path == '.' else '%s/%s' % (parent_path, g['name'])))
                    lines.append('layout_mode = 0')
                    lines.append('texture = ExtResource("%s")' % add_tex(res))
                    lines.append('size = Vector2(%.1f, %.1f)' % (iw, ih))

            elif ctype == 'ListViewObjectData':
                head('ScrollContainer')
                lines.append('layout_mode = 0')
                lines.append('')
                lines.append('[node name="Inner" type="VBoxContainer" parent="%s"]' % (
                    g['name'] if parent_path == '.' else '%s/%s' % (parent_path, g['name'])))
                lines.append('layout_mode = 2')
                lines.append('custom_minimum_size = Vector2(%.1f, 0)' % g['w'])
                child_parent_h = g['h']
                self.stats['listview'] += 1

            elif ctype == 'CheckBoxObjectData':
                head('CheckButton')
                self.stats['checkbox'] += 1

            elif ctype == 'SliderObjectData':
                head('HSlider')
                self.stats['slider'] += 1

            elif ctype == 'LoadingBarObjectData':
                head('ProgressBar')
                lines.append('value = %.1f' % num(od, 'ProgressInfo', 0.0))
                self.stats['loadingbar'] += 1

            elif ctype == 'TextFieldObjectData':
                head('LineEdit')
                lines.append('text = %s' % json.dumps(od.get('LabelText') or '', ensure_ascii=False))
                lines.append('placeholder_text = %s' % json.dumps(od.get('PlaceHolderText') or '', ensure_ascii=False))
                lines.append('theme_override_font_sizes/font_size = %d' % int(num(od, 'FontSize', 20)))
                self.stats['textfield'] += 1

            else:
                head('Control')
                self.stats['unknown_' + ctype] += 1
                self.problems.append([tag, 'unknown-ctype', ctype])

            body.extend(lines)
            child_path = g['name'] if parent_path == '.' else '%s/%s' % (parent_path, g['name'])
            if ctype in ('PanelObjectData', 'ScrollViewObjectData', 'ListViewObjectData') and children:
                child_path = child_path + '/Inner' if ctype in ('ScrollViewObjectData', 'ListViewObjectData') else child_path
                if ctype == 'PanelObjectData':
                    child_path = g['name'] if parent_path == '.' else '%s/%s' % (parent_path, g['name'])
            used = set()
            for ch in children:
                emit(ch, child_path, child_parent_h, used)

        # 根节点
        used0 = set()
        body.append('[node name="%s" type="Control"]' % safe_name(name))
        body.append('layout_mode = 3')
        body.append('anchors_preset = 0')
        body.append('offset_right = %.1f' % rw)
        body.append('offset_bottom = %.1f' % rh)
        for ch in (root_od.get('Children') or []):
            emit(ch, '.', rh, used0)

        out = ['[gd_scene load_steps=%d format=3]' % (len(ext) + len(sub) + 1), '']
        if ext:
            out += ext + ['']
        if sub:
            out += sub + ['']
        out += body
        os.makedirs(os.path.dirname(out_path), exist_ok=True)
        with open(out_path, 'w', encoding='utf-8') as f:
            f.write('\n'.join(out) + '\n')
        return name

    @staticmethod
    def _halign(od):
        v = od.get('HorizontalAlignmentType') or od.get('HorizontalType') or ''
        return {'Align_Left': 0, 'Align_HorizontalCenter': 1, 'Align_Right': 2}.get(v, 0)

    @staticmethod
    def _valign(od):
        v = od.get('VerticalAlignmentType') or od.get('VerticalType') or ''
        return {'Align_Top': 0, 'Align_VerticalCenter': 1, 'Align_Bottom': 2}.get(v, 1)


def main():
    args = [a for a in sys.argv[1:] if not a.startswith('--')]
    only = args[0] if args else None
    out_dir = os.path.join(ROOT, 'scenes', 'preview') if PLACEHOLDER else OUT_DIR
    prefabs = [p for p in sorted(glob.glob(os.path.join(SRC_UI, '*.json')))
               if not os.path.basename(p).startswith('_')]
    cv = Converter()
    n = cv.resolve_plist_map(prefabs)
    print('plist -> atlas 目录：%d 条' % n)
    ok = 0
    for p in prefabs:
        stem = os.path.splitext(os.path.basename(p))[0]
        try:
            nm = json.load(open(p, encoding='utf-8')).get('Name') or stem
        except Exception:
            continue
        if only and only not in (nm, stem):
            continue
        try:
            # 文件名用来源文件 stem（同名面板有 Layer_/Node_.._ZM/_RW 多版本，不能被覆盖）
            cv.convert(p, os.path.join(out_dir, '%s.tscn' % stem))
            ok += 1
        except Exception as e:
            cv.problems.append([stem, 'convert-error', repr(e)])
    print('转换完成：%d 个 -> %s' % (ok, out_dir))
    for k in sorted(cv.stats):
        print('  %-22s %d' % (k, cv.stats[k]))
    rep = os.path.join(out_dir, '_convert_report.csv')
    with open(rep, 'w', encoding='utf-8-sig', newline='') as f:
        w = csv.writer(f)
        w.writerow(['prefab', 'kind', 'detail'])
        w.writerows(cv.problems)
    print('问题条目：%d -> %s' % (len(cv.problems), rep))

    # 缺图清单：按逻辑路径聚合，附候选散图（同尺寸），供人工一次性指定
    if MISS_LOG:
        import glob as _g
        from PIL import Image
        size_map = defaultdict(list)
        for g2 in ('png', 'jpg'):
            for f2 in _g.glob(os.path.join(LOOSE_DIR, g2, '*.png')) + _g.glob(os.path.join(LOOSE_DIR, g2, '*.jpg')):
                try:
                    with Image.open(f2) as im:
                        size_map['%dx%d' % im.size].append(os.path.basename(f2))
                except Exception:
                    pass
        man = os.path.join(out_dir, '_missing_textures.csv')
        with open(man, 'w', encoding='utf-8-sig', newline='') as f:
            w = csv.writer(f)
            w.writerow(['logical_path', 'type', 'sizes', 'prefab_count', 'prefabs', 'candidates'])
            for lp, info in sorted(MISS_LOG.items(), key=lambda kv: -len(kv[1]['prefabs'])):
                szs = sorted(info['size'])
                cands = []
                for s in szs:
                    cands += size_map.get(s, [])
                w.writerow([lp, ('atlas-miss' if info['plist'] else 'loose'),
                            ';'.join(szs), len(info['prefabs']),
                            ';'.join(sorted(info['prefabs'])[:6]), ';'.join(sorted(set(cands))[:8])])
        print('缺图清单：%d 条 -> %s' % (len(MISS_LOG), man))


if __name__ == '__main__':
    main()
