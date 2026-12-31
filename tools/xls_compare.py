"""Compare the formula code in two .xls files, cell by cell in column AN, leaving out how names are numbered."""
import sys; from xls_records import *
def get(p):
    o = {}; names = [r[15:15 + r[3] * (1 + (r[14] & 1))] for _, t, r in records(book(p)) if t == 0x18]; ext = [r[8:8 + r[6]] for _, t, r in records(book(p)) if t == 0x23]; last = None
    def plain(d):
        i = 0; out = []
        while i < len(d):
            t = d[i]
            if t & 0x9F in (0x03,) and t >= 0x20 and (t & 0x1F) == 3: out.append(names[struct.unpack_from("<H", d, i + 1)[0] - 1].decode("latin1")); i += 5; continue
            if t >= 0x20 and (t & 0x1F) == 0x19: out.append(ext[struct.unpack_from("<H", d, i + 3)[0] - 1].decode("latin1")); i += 7; continue
            u = t if t < 0x20 else t & 0x1F | 0x20; n = 1 + (0 if u < 0x17 else 2 + d[i + 1] * (1 + (d[i + 2] & 1)) if u == 0x17 else (3 + (struct.unpack_from("<H", d, i + 2)[0] + 1) * 2 if d[i + 1] == 4 else 3) if u == 0x19 else {0x1C: 1, 0x1D: 1, 0x1E: 2, 0x1F: 8, 0x20: 7, 0x21: 2, 0x22: 3, 0x24: 4, 0x25: 8, 0x26: 6, 0x27: 6, 0x28: 6, 0x29: 2, 0x2A: 4, 0x2B: 8, 0x3A: 6, 0x3B: 10, 0x3C: 6, 0x3D: 10}.get(u, 0)); out.append(d[i:i + n].hex()); i += n
        return " ".join(out)
    for _, t, r in records(book(p)):
        if t == 6: a, c = struct.unpack_from("<HH", r); last = a + 1 if c == 39 else None; k = struct.unpack_from("<H", r, 20)[0]; last and o.__setitem__(last, plain(r[22:22 + k]) if r[22] != 1 else "in array")
        if t in (0x221, 0x4BC) and last: h = 14 if t == 0x221 else 10; k = struct.unpack_from("<H", r, h - 2)[0]; o[last] = "{" + plain(r[h:h + k]) + "}"
    return o
a, b = get(sys.argv[1]), get(sys.argv[2]); d = [k for k in a if a[k] != b.get(k)]; print(len(d), "differ of", len(a))
for k in d[:int(sys.argv[3]) if len(sys.argv) > 3 else 60]: print(k, "\n   ", a[k][:170], "\n   ", b.get(k, "none")[:170])
