# -*- coding: utf-8 -*-
"""把 E:\\f2\\fanby\\godot_export 的导出包灌进 khd 工程（res:// 结构）。

只做搬运 + 改名 + 建目录，不改像素；重复执行是幂等的（按 mtime/size 跳过）。
"""
import os, shutil, glob, json, sys

SRC = r'E:\f2\fanby\godot_export'
DST = r'E:\f2\fanby\khd'

CJK_FONT = r'C:\Windows\Fonts\NotoSansSC-VF.ttf'   # OFL 许可，可随包分发


def cp(src, dst):
    os.makedirs(os.path.dirname(dst), exist_ok=True)
    if os.path.isfile(dst) and os.path.getsize(dst) == os.path.getsize(src):
        return 0
    shutil.copy2(src, dst)
    return 1


n = {'atlas': 0, 'loose': 0, 'audio': 0, 'table': 0, 'font': 0}

# 1) 图集切图（含 _atlas.json，运行时可据此建 AtlasTexture）
for d in sorted(glob.glob(os.path.join(SRC, '02_sprites', '*'))):
    if not os.path.isdir(d):
        continue
    name = os.path.basename(d)
    for f in glob.glob(os.path.join(d, '*')):
        if f.lower().endswith('_atlas.json'):
            n['atlas'] += cp(f, os.path.join(DST, 'assets', 'ui', 'atlas', name, '_atlas.json'))
        elif f.lower().endswith('.png'):
            n['atlas'] += cp(f, os.path.join(DST, 'assets', 'ui', 'atlas', name, os.path.basename(f)))

# 2) 散图（跳过缩略图总览和索引 csv）
for d in sorted(glob.glob(os.path.join(SRC, '02_sprites_loose', '*'))):
    if not os.path.isdir(d):
        continue
    g = os.path.basename(d)
    for f in glob.glob(os.path.join(d, '*')):
        if os.path.splitext(f)[1].lower() in ('.png', '.jpg'):
            n['loose'] += cp(f, os.path.join(DST, 'assets', 'ui', 'loose', g, os.path.basename(f)))

# 3) 音频：music/pre_bgm 归 bgm，其余归 sfx
for d in sorted(glob.glob(os.path.join(SRC, '05_audio', 'ogg', '*'))):
    if not os.path.isdir(d):
        continue
    fsb = os.path.basename(d)
    bucket = 'bgm' if fsb in ('music', 'pre_bgm') else 'sfx'
    for f in glob.glob(os.path.join(d, '*.ogg')):
        n['audio'] += cp(f, os.path.join(DST, 'assets', 'audio', bucket, os.path.basename(f)))

# 4) 表 + 语言
#    注意：.json 会被 Godot 当资源导入，安卓包里不一定还是明文文件；
#    这里统一改成 .tbl（未知扩展名原样打进包），运行时用 FileAccess 读。
for f in glob.glob(os.path.join(SRC, '03_tables', '*.json')):
    b = os.path.basename(f)
    if b == 'language_cn.json':
        continue
    stem = os.path.splitext(b)[0]
    n['table'] += cp(f, os.path.join(DST, 'data', 'tables', stem + '.tbl'))
n['table'] += cp(os.path.join(SRC, '03_tables', 'language_cn.json'), os.path.join(DST, 'data', 'i18n', 'cn.tbl'))

# 5) 字体：原版拉丁字体 + CJK（思源/Noto SC，OFL）
n['font'] += cp(os.path.join(SRC, '06_fonts', 'CitadinaMedium.ttf'), os.path.join(DST, 'assets', 'fonts', 'CitadinaMedium.ttf'))
if os.path.isfile(CJK_FONT):
    n['font'] += cp(CJK_FONT, os.path.join(DST, 'assets', 'fonts', 'NotoSansSC-VF.ttf'))
else:
    print('!! 没找到 CJK 字体', CJK_FONT)

# 6) 协议文件留档（运行时不读，给客户端 cmd_spec 对照用）
n['table'] += cp(os.path.join(SRC, '07_proto', 'Msg.proto'), os.path.join(DST, 'data', 'proto', 'Msg.proto'))

print('复制完成:', n)
tot = 0
for r, _, fs in os.walk(DST):
    tot += len(fs)
print('工程内文件总数:', tot)
