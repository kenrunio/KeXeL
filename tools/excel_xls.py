"""make: have Excel write an .xls holding every formula in formulas.txt and one of everything else, for the reader's test.
check FILE [FORMULAS.json]: have Excel open an .xls of ours and say what it sees."""
import json, os, sys, win32com.client as w
here = os.path.dirname(os.path.abspath(__file__)); tests = os.path.join(here, "..", "crates", "files", "tests"); x = w.DispatchEx("Excel.Application"); x.Visible = False; x.DisplayAlerts = False; x.ScreenUpdating = False
def val(v): return None if v is None else v if isinstance(v, (bool, str)) else {"err": v + 2146828288} if isinstance(v, int) and v < -2146820000 else float(v)
def seen(s, cells): return [[a, s.Range(a).Formula2, val(s.Range(a).Value2)] for a in cells]
try:
    if sys.argv[1] == "make":
        b = x.Workbooks.Add(); d = b.Worksheets(1); d.Name = "Data"; x.Calculation = -4135
        for a, v in json.load(open(os.path.join(here, "data.json"), encoding="utf8")).items():
            if isinstance(v, dict): d.Range(a).Formula = v["f"]
            else: d.Range(a).Value2 = v
        cells = []; r = 101
        for line in open(os.path.join(here, "formulas.txt"), encoding="utf8"):
            f = line.rstrip("\n")
            if not f or f.startswith("#"): continue
            try: d.Cells(r, 40).Formula2 = f
            except Exception: continue
            cells.append(f"AN{r}"); r += 25
        s = b.Worksheets.Add(None, d); assert s.Index == 2; s.Name = "It's a look"; s.Range("A1:D1").Value = (("Month", "Sales", "Budget", "Costs"),)
        for i, q in enumerate([("Jan", 42, 45, 30), ("Feb", 38, 45, 29), ("Mar", 55, 50, 35), ("Apr", 61, 55, 38)]): s.Range(f"A{i+2}:D{i+2}").Value = (q,)
        s.Range("F2:F5").Formula = "=B2-$C2"; s.Range("G1").FormulaArray = "=SUM(B2:B5*C2:C5)"; b.Names.Add("Rate", "=Data!$A$1"); s.Range("G2").Formula = "=Rate*2"; s.Names.Add("Mine", "='It''s a look'!$B$2"); s.Range("G3").Formula = "=Mine+1"; s.Range("G4").Formula = "=SUM(Data!A1:A3)"; s.Range("H1").Value = "שלום עולם " * 900; s.Range("H2").Formula = '=REPT("é",300)'
        g = s.Range("A1:D1"); g.Font.Bold = True; g.Interior.Color = 0x00CCFF; g.Borders(9).LineStyle = 1; g.Font.Color = 0x563412; s.Range("B2:B5").NumberFormat = "#,##0.00"; s.Range("E1").Formula = "=DATE(2024,3,5)"; s.Range("E1").NumberFormat = "dd/mm/yyyy"; s.Range("A2").HorizontalAlignment = -4108; s.Range("A2").WrapText = True
        s.Range("A20:C21").Merge(); s.Range("A1").AddComment("Check this"); s.Hyperlinks.Add(s.Range("A3"), "https://example.com/?a=1&b=2"); s.Columns(2).ColumnWidth = 20; s.Rows(4).RowHeight = 30; s.Rows(10).Hidden = True; s.Columns(12).Hidden = True
        k = s.Range("B2:B5").FormatConditions.Add(1, 5, "=50"); k.Interior.Color = 0xCEC7FF; k.Font.Color = 0x06009C
        for i, t in enumerate([51, 52, 65, 5, -4120, -4169, 57, 1, 81, -4111]): c = s.ChartObjects().Add(500 + i % 3 * 370, 10 + i // 3 * 230, 360, 216).Chart; c.SetSourceData(s.Range("A1:B5" if t in (5, -4120) else "A1:D5"), 2); c.ChartType = 51 if t == -4111 else t; c.HasTitle = True; c.ChartTitle.Text = f"Kind {t}"; (setattr(c.SeriesCollection(3), "ChartType", 65) if t == -4111 else None)
        s.Range("A1:D5").AutoFilter(1, "Jan"); s.Activate(); x.ActiveWindow.SplitRow = 1; x.ActiveWindow.SplitColumn = 1; x.ActiveWindow.FreezePanes = True; x.Calculation = -4105; b.RemovePersonalInformation = True; b.CheckCompatibility = False
        p = os.path.abspath(os.path.join(tests, "made_by_excel.xls")); b.SaveAs(p, 56); b.Close(False); b = x.Workbooks.Open(p, ReadOnly=True); L = seen(b.Worksheets("Data"), cells); assert all(q[1] for q in L), "blank formulas"; json.dump(L, open(os.path.join(tests, "made_by_excel_xls.json"), "w", encoding="utf8"), ensure_ascii=False, indent=0); print("made", len(cells)); b.Close(False)
    else:
        b = x.Workbooks.Open(os.path.abspath(sys.argv[2]), ReadOnly=True); print("sheets", [s.Name for s in b.Worksheets], "names", [n.Name + n.RefersTo for n in b.Names][:9])
        if len(sys.argv) > 3:
            x.CalculateFull(); L = json.load(open(sys.argv[3], encoding="utf8")); s = b.Worksheets(1); bad = 0
            for a, f, v in L:
                g, u = s.Range(a).Formula2, val(s.Range(a).Value2); same = u == v or isinstance(u, float) and isinstance(v, float) and abs(u - v) <= 1e-9 * max(1, abs(v))
                if (g != f or not same) and not any(t in f for t in ("RAND", "NOW(", "TODAY(")): bad += 1; print(a, f, "|", g if g != f else "", "|", v, "->", u) if bad < 60 else None
            print(len(L), "formulas,", bad, "different")
        s = b.Worksheets(b.Worksheets.Count); print("bold", s.Range("A1").Font.Bold, "fill", hex(int(s.Range("A1").Interior.Color)), "ink", hex(int(s.Range("A1").Font.Color)), "line", s.Range("A1").Borders(9).LineStyle, "date", s.Range("E1").Text, "number", s.Range("B2").Text, "wrap", s.Range("A2").WrapText, "merged", s.Range("A20").MergeArea.Address, "note", s.Range("A1").Comment and s.Range("A1").Comment.Text(), "links", [h.Address for h in s.Hyperlinks], "wide", s.Columns(2).ColumnWidth, "tall", s.Rows(4).RowHeight, "hidden", s.Rows(10).Hidden, s.Columns(12).Hidden, "rules", [(r.Operator, r.Formula1, hex(int(r.Interior.Color or 0)), hex(int(r.Font.Color or 0))) for r in s.Cells.FormatConditions], "filter", s.AutoFilterMode and s.AutoFilter.Range.Address, "long", len(s.Range("H1").Text), len(str(s.Range("H2").Value)), str(s.Range("H1").Value)[:9]); print([(a, s.Range(a).Formula, s.Range(a).Text) for a in ("F3", "G1", "G2", "G3", "G4")]); s.Activate(); print("frozen", x.ActiveWindow.FreezePanes, x.ActiveWindow.SplitRow, x.ActiveWindow.SplitColumn, "shapes", s.Shapes.Count); b.Close(False)
finally: x.Quit()
