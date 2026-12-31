"""Ask a private, hidden Excel for the answer to every line of formulas.txt.
Writes crates/engine/tests/excel_answers.json, which the engine's tests must match."""
import json, os, datetime
import win32com.client as w
here = os.path.dirname(os.path.abspath(__file__))
ERR = {2000:"#NULL!",2007:"#DIV/0!",2015:"#VALUE!",2023:"#REF!",2029:"#NAME?",2036:"#NUM!",2042:"#N/A",2045:"#SPILL!",2050:"#CALC!"}
data = json.load(open(os.path.join(here, "data.json"), encoding="utf8"))
def conv(v):
    if v is None: return None
    if isinstance(v, bool) or isinstance(v, str): return v
    if isinstance(v, int) and v < -2146820000: return {"err": ERR.get(v + 2146828288 , str(v))}
    return float(v)
x = w.DispatchEx("Excel.Application")
try:
    x.Visible = False; x.DisplayAlerts = False
    wb = x.Workbooks.Add(); d = wb.Worksheets(1); d.Name = "Data"
    for a, v in data.items():
        if isinstance(v, dict): d.Range(a).Formula = v["f"]
        else: d.Range(a).Value2 = v
    out = []
    for line in open(os.path.join(here, "formulas.txt"), encoding="utf8"):
        f = line.rstrip("\n")
        if not f or f.startswith("#"): continue
        c = d.Range("AA20")
        try: c.Formula2 = f
        except Exception as e:
            print("Excel refused", f); continue
        try: sp = c.SpillingToRange
        except Exception: sp = None
        if sp is not None and sp.Count > 1:
            val = {"arr": [[conv(v) for v in r] for r in sp.Value2]}
        else: val = conv(c.Value2)
        out.append([f, val]); c.ClearContents()
    json.dump(out, open(os.path.join(here, "../crates/engine/tests/excel_answers.json"), "w", encoding="utf8"), ensure_ascii=False, indent=0)
    print(x.Version, len(out), "answers")
finally:
    wb.Close(False); x.Quit()
