"""Search APK .jsc entries for key strings; compare lang tables."""
import sys
import zipfile


def main(apk):
    zf = zipfile.ZipFile(apk)
    targets = {
        "5atP0l88Qie9z4462911048d121114EB47748W08l4H6": ("Language_cn?", ["雇佣兵", "技能经验转化", "全部"]),
        "518163145l8442449064364c672445479425C3r207c4": ("Language_en?", ["Mercenary", "Convert Skill EXP", "ALL"]),
    }
    for i in zf.infolist():
        n = i.filename
        for probe, (label, needles) in targets.items():
            if probe in n and n.endswith(".jsc"):
                data = zf.read(i)
                print(f"{label} {n} len={len(data)}")
                for nd in needles:
                    enc = nd.encode("utf-8")
                    cnt = data.count(enc)
                    print(f"   {nd!r}: {cnt} hits")
                break


if __name__ == "__main__":
    main(sys.argv[1])
