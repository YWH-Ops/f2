"""Search files for a string in multiple encodings."""
import os
import sys

def encodings(text):
    yield "utf8", text.encode("utf-8")
    yield "utf16le", text.encode("utf-16-le")
    yield "utf16be", text.encode("utf-16-be")
    yield "cp1251", text.encode("cp1251", errors="ignore")

def main(root, needle):
    for dirpath, _, files in os.walk(root):
        for fn in files:
            path = os.path.join(dirpath, fn)
            try:
                with open(path, "rb") as fh:
                    data = fh.read()
            except OSError:
                continue
            for enc, pat in encodings(needle):
                if pat in data:
                    print(f"FOUND {enc} in {path}")
                    break

if __name__ == "__main__":
    main(sys.argv[1], sys.argv[2])
