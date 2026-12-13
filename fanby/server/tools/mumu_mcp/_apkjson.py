"""Check whether APK .json entries are plain or encrypted; dump sample bytes."""
import sys
import zipfile

def main(apk, needle):
    zf = zipfile.ZipFile(apk)
    for info in zf.infolist():
        if not info.filename.endswith(".json"):
            continue
        data = zf.read(info)
        head = data[:120]
        printable = all(32 <= b < 127 or b in (9, 10, 13) for b in data[:200])
        if printable:
            print("PLAIN:", info.filename, head[:80])
            return
    print("all json entries binary/encrypted")

if __name__ == "__main__":
    main(sys.argv[1], sys.argv[2])
