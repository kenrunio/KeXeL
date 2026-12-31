"""Asks Excel what each formula is called in R1C1, for rc_check.mjs. Opens a hidden Excel of its own and closes it."""
import json, os, win32com.client as w
here = os.path.dirname(os.path.abspath(__file__))
F = """=A1|=$A$1|=A$1|=$A1|=A1:B9|=$A$1:B9|=SUM(A:A)|=SUM($B:$D)|=SUM(B:$D)|=SUM(1:1)|=SUM($2:4)|=SUM(D4:D4)|=Other!A1+'My data'!$C$3|=SUM('My data'!A1:C3)|="A1"&A1|=IF(A1>5,"R1C1",B2)
=LOG10(A1)|=XFD1048576|=ATAN2(A1,B1)|=A1%|=-A1^2|=Rate1*A1|=Rate_1+B2|=SUM(A1:A3,C1:C3)|=SUM((A1:B2,C3))|=1E5+A1|=A1&"it's A1"&B1|=INDEX(A1:C3,2,2):C3|=SUM(B:B B2:C3)|=LET(x,A1,x*2)|=COUNTIF($A$1:$A$9,">"&B1)|=D4|=D5|=E4|=C3""".replace("\n", "|").split("|")
x = w.DispatchEx("Excel.Application"); x.DisplayAlerts = False
try:
    b = x.Workbooks.Add(); s = b.Worksheets(1); s.Name = "Main"; b.Worksheets.Add(None, s).Name = "Other"; b.Worksheets.Add(None, s).Name = "My data"
    b.Names.Add("Rate1x", "=Main!$Z$1"); b.Names.Add("Rate1", "=Main!$Z$1") ; b.Names.Add("Rate_1", "=Main!$Z$2"); o = []
    for r, c in ((4, 4), (1, 1), (200, 30)):
        k = s.Cells(r, c)
        for f in F: k.Formula2 = f; o.append([r - 1, c - 1, k.Formula2, k.Formula2R1C1])
    json.dump(o, open(os.path.join(here, "rc_by_excel.json"), "w"), indent=0); print(len(o))
finally: x.DisplayAlerts = False; [k.Close(False) for k in list(x.Workbooks)]; x.Quit()
