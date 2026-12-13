"""In-place same-length atom patch: 'NEW' -> '新' in .jsc language bundles."""
import os
import sys
import zipfile

PAT = b"\x07\x00\x00\x00NEW"
REP = b"\x07\x00\x00\x00\xe6\x96\xb0"  # '新' UTF-8


def main(apk_path, dst, extra_pairs=None):
    zf = zipfile.ZipFile(apk_path)
    pairs = [(PAT, REP)] + list(extra_pairs or [])
    changed = {}
    for info in zf.infolist():
        if not info.filename.endswith(".jsc"):
            continue
        data = zf.read(info.filename)
        new = data
        n = 0
        for pat, rep in pairs:
            c = new.count(pat)
            if c:
                new = new.replace(pat, rep)
                n += c
        if n:
            changed[info.filename] = new
            print(f"{info.filename[-24:]}: {n} replacements")
    if not changed:
        print("no jsc changes")
        return
    if os.path.exists(dst):
        os.remove(dst)
    zo = zipfile.ZipFile(dst, "w")
    for info in zf.infolist():
        if info.filename in changed:
            zo.writestr(info, changed[info.filename], compress_type=info.compress_type)
            continue
        if info.filename.startswith("META-INF/"):
            continue
        zo.writestr(info, zf.read(info.filename), compress_type=info.compress_type)
    zo.close()
    print("wrote", dst)


if __name__ == "__main__":
    main(sys.argv[1], sys.argv[2])
