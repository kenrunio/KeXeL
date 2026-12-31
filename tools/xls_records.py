"""List the records of an .xls file: python xls_records.py FILE [hex ids, comma separated] [longest]"""
import struct, sys
def book(p):
    d = open(p, "rb").read(); ss = 1 << struct.unpack_from("<H", d, 30)[0]; fat = []
    for i in range(struct.unpack_from("<I", d, 44)[0]): fat += struct.unpack_from("<%dI" % (ss // 4), d, 512 + struct.unpack_from("<I", d, 76 + 4 * i)[0] * ss)
    def chain(s):
        o = []
        while s < 0xFFFFFFF0: o.append(d[512 + s * ss:512 + (s + 1) * ss]); s = fat[s]
        return b"".join(o)
    dr = chain(struct.unpack_from("<I", d, 48)[0])
    for i in range(0, len(dr), 128):
        n = struct.unpack_from("<H", dr, i + 64)[0]
        if dr[i:i + max(n - 2, 0)].decode("utf-16le") == "Workbook": return chain(struct.unpack_from("<I", dr, i + 116)[0])
def records(w):
    i = 0
    while i + 4 <= len(w):
        t, n = struct.unpack_from("<HH", w, i)
        if t == 0 and n == 0: return
        yield i, t, w[i + 4:i + 4 + n]; i += 4 + n
if __name__ == "__main__":
    want = {int(x, 16) for x in sys.argv[2].split(",")} if len(sys.argv) > 2 and sys.argv[2] else None; most = int(sys.argv[3]) if len(sys.argv) > 3 else 60
    for i, t, r in records(book(sys.argv[1])):
        if want is None or t in want: print(f"{i:7} {t:4x} {len(r):5} {r[:most].hex(' ')}")
