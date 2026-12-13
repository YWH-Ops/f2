"""Scan APK entries for a string in multiple encodings (raw bytes)."""
import sys
import zipfile

def encodings(text):
    yield "utf8", text.encode("utf-8")
    yield "utf16le", text.encode("utf-16-le")
    yield "utf16be", text.encode("utf-16-be")

def main(apk, needle):
    zf = zipfile.ZipFile(apk)
    for info in zf.infolist():
        try:
            data = zf.read(info)
        except Exception:
            continue
        for enc, pat in encodings(needle):
            if pat in data:
                print(f"FOUND {enc} in {info.filename}")
                # find context
                i = data.find(pat)
                ctx = data[max(0, i - 60):i + len(pat) + 60]
                print("ctx:", ctx[:200])
                break

if __name__ == "__main__":
    main(sys.argv[1], sys.argv[2])
