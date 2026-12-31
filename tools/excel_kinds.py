"""Which of the files in a folder will Excel open?"""
import sys, os, win32com.client as w
x = w.DispatchEx("Excel.Application"); x.Visible = False; x.DisplayAlerts = False; good, bad = [], []
try:
    for f in sorted(os.listdir(sys.argv[1])):
        if not f.endswith(".xlsx"): continue
        try: b = x.Workbooks.Open(os.path.abspath(os.path.join(sys.argv[1], f)), ReadOnly=True); n = b.Worksheets(1).Shapes.Count; b.Close(False); good.append(f"{f[:-5]}:{n}")
        except Exception: bad.append(f[:-5])
finally: x.Quit()
print("opened", *good); print("REFUSED", *bad)
