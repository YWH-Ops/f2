"""Pull a device file via base64 and parse string content."""
import base64
import subprocess
import sys

ADB = r"D:\Program Files\Netease\MuMu\nx_main\adb.exe"
SERIAL = "127.0.0.1:16416"

def main(remote, out, needle):
    raw = subprocess.run(
        [ADB, "-s", SERIAL, "shell", f"su 0 base64 {remote}"],
        capture_output=True,
    ).stdout.decode("ascii", errors="ignore").replace("\r", "")
    data = base64.b64decode(raw)
    with open(out, "wb") as fh:
        fh.write(data)
    print("size", len(data))
    s = data.decode("utf-8", errors="ignore")
    start = 0
    while True:
        i = s.find(needle, start)
        if i < 0:
            break
        print("--- match at", i)
        print(s[max(0, i - 120):i + 300])
        start = i + 1

if __name__ == "__main__":
    main(sys.argv[1], sys.argv[2], sys.argv[3])
