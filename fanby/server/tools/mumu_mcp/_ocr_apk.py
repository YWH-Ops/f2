"""OCR all PNG entries inside an APK; report files containing a needle."""
import io
import sys
import zipfile

from rapidocr_onnxruntime import RapidOCR

def main(apk, needles):
    engine = RapidOCR()
    zf = zipfile.ZipFile(apk)
    pngs = [i for i in zf.infolist() if i.filename.lower().endswith(".png")]
    print(f"scanning {len(pngs)} pngs")
    for n, info in enumerate(pngs):
        try:
            data = zf.read(info)
        except Exception:
            continue
        try:
            res, _ = engine(data)
        except Exception:
            continue
        if not res:
            continue
        texts = [r[1] for r in res]
        joined = " ".join(texts)
        for nd in needles:
            if nd.lower() in joined.lower():
                print(f"HIT [{nd}] {info.filename}: {texts[:12]}")
                break
        if n % 50 == 0:
            print(f"...{n}/{len(pngs)}", flush=True)

if __name__ == "__main__":
    main(sys.argv[1], sys.argv[2:])
