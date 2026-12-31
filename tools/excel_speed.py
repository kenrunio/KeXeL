"""Times a private, hidden Excel on the same sheets as crates/gpu/examples/speed.rs.
Prints name, middle time in ms of a full recalculation, the check value, and how many runs."""
import sys, time, statistics
import win32com.client as w
mix = lambda i, m: ((i * 2654435761 & 0xffffffff) >> 7) % m
def arith():
    n = 1000000; return n, {"A": [r * .5 for r in range(n)], "B": [mix(r, 1000) + 1. for r in range(n)]}, [("C1:C%d" % n, "=A1*B1+A1/B1-3"), ("D1:D%d" % n, "=IF(C1>1000,C1*0.9,C1+1)"), ("E1:E%d" % n, "=ROUND(D1/7,2)")], "E%d" % n
def balance():
    n = 1000000; return n, {"A": [float(mix(r, 100)) for r in range(n)]}, [("B1", "=A1"), ("B2:B%d" % n, "=B1+A2")], "B%d" % n
def vlookup():
    n = 100000; return n, {"A": [float(mix(r, 1 << 25)) for r in range(n)], "B": [float(r) for r in range(n)], "D": [float(mix(r * 7 % n, 1 << 25)) for r in range(n)]}, [("E1:E%d" % n, "=VLOOKUP(D1,$A$1:$B$100000,2,FALSE)")], "E%d" % n
def sumifs_eq():
    n = 100000; return n, {"A": [float(mix(r, 5000)) for r in range(n)], "B": [float(mix(r + 9, 50)) for r in range(n)], "C": [float(r) for r in range(n)]}, [("E1:E20000", "=SUMIFS($C$1:$C$100000,$A$1:$A$100000,A1,$B$1:$B$100000,B1)")], "E20000"
def sumifs_range():
    n = 100000; return n, {"A": [float(mix(r, 100000)) for r in range(n)], "B": [float(mix(r + 9, 5000)) for r in range(n)], "C": [float(r % 97) for r in range(n)]}, [("E1:E20000", '=SUMIFS($C$1:$C$100000,$A$1:$A$100000,">="&A1,$B$1:$B$100000,"<"&B1)')], "E20000"
def growing_sum():
    n = 100000; return n, {"A": [float(mix(r, 100)) for r in range(n)]}, [("B1:B%d" % n, "=SUM(A$1:A1)")], "B%d" % n
x = w.DispatchEx("Excel.Application")
try:
    x.Visible = False; x.DisplayAlerts = False; x.ScreenUpdating = False
    for name in sys.argv[1:]:
        wb = x.Workbooks.Add(); x.Calculation = -4135; d = wb.Worksheets(1); n, cols, forms, check = globals()[name]()
        for c, v in cols.items():
            for a in range(0, n, 200000): d.Range("%s%d:%s%d" % (c, a + 1, c, min(n, a + 200000))).Value2 = [(k,) for k in v[a:a + 200000]]
        for a, f in forms: d.Range(a).Formula = f
        x.CalculateFull(); t = []
        while len(t) < 5 and sum(t) < 6000: s = time.perf_counter(); x.CalculateFull(); t.append((time.perf_counter() - s) * 1000)
        print(name, "%.1f" % statistics.median(t), d.Range(check).Value2, len(t), "runs", flush=True); wb.Close(False)
    print("Excel", x.Version, x.Build, "threads", x.MultiThreadedCalculation.ThreadCount)
finally: x.Quit()
