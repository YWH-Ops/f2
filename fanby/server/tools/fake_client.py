import socket, struct, sys, time

KEY = b"Pinot20161213"
HDR = 10


def mask(b):
    return bytes(c ^ KEY[i % 13] for i, c in enumerate(b))


def enc(pid, body=b"", flags=0):
    h = struct.pack("<HI", pid, 0)[:2] + b"\x00\x00\x00\x00"
    h += len(body).to_bytes(3, "little") + bytes([flags])
    return mask(h + body)


class C:
    def __init__(self, host, port):
        self.s = socket.create_connection((host, port), timeout=5)
        self.buf = b""

    def send(self, pid, body=b""):
        raw = enc(pid, body)
        self.s.sendall(raw)
        print("TX", pid, body.hex())

    def recv(self):
        while True:
            while len(self.buf) < HDR:
                d = self.s.recv(4096)
                if not d:
                    return None
                self.buf += d
            h = mask(self.buf[:HDR])
            pid = struct.unpack_from("<H", h, 0)[0]
            ln = int.from_bytes(h[6:9], "little")
            total = HDR + ln
            while len(self.buf) < total:
                d = self.s.recv(4096)
                if not d:
                    return None
                self.buf += d
            raw = mask(self.buf[:total])
            self.buf = self.buf[total:]
            body = raw[HDR:]
            print("RX", pid, "len", ln, "hex", body[:64].hex())
            return pid, body


def main():
    host = sys.argv[1] if len(sys.argv) > 1 else "127.0.0.1"
    port = int(sys.argv[2]) if len(sys.argv) > 2 else 9100
    c = C(host, port)

    info = b"10001|test|android|0.2.30"
    c.send(450, bytes([len(info)]) + info)
    for _ in range(2):
        r = c.recv()
        if r is None:
            print("closed")
            return
        pid, body = r
        if pid == 3:
            cmd_id, jlen = struct.unpack_from("<II", body, 0)
            js = body[8:8 + jlen]
            off = 8 + jlen
            plen = struct.unpack_from("<I", body, off)[0]
            pb = body[off + 4:off + 4 + plen]
            print("   GCJsonCmd cmd", cmd_id, "json", js, "pb", pb.hex())

    js = b'{"test":1}'
    c.send(505, struct.pack("<II", 1234, len(js)) + js)
    r = c.recv()
    if r:
        pid, body = r
        cmd_id, jlen = struct.unpack_from("<II", body, 0)
        print("   reply cmd", cmd_id, "json", body[8:8 + jlen])
    time.sleep(0.2)
    c.s.close()


if __name__ == "__main__":
    main()
