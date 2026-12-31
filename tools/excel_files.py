"""make: have Excel write a small workbook for the reader test. check: have Excel open ours and print what it sees."""
import sys, os, win32com.client as w
here = os.path.dirname(os.path.abspath(__file__)); x = w.DispatchEx("Excel.Application"); x.Visible = False; x.DisplayAlerts = False
try:
    if sys.argv[1] == "make":
        b = x.Workbooks.Add(); s = b.Worksheets(1); s.Name = "First"
        for r in range(1, 6): s.Cells(r, 1).Value = r
        s.Range("B1:B5").Formula = "=A1*2"; s.Range("D1").Formula2 = "=SEQUENCE(3)"; s.Range("E1").Formula2 = "=SUM(D1#)"; s.Range("F1").Formula2 = "=XLOOKUP(2,A1:A5,B1:B5)"
        g = s.Range("G1"); g.Value = 1234.5; g.NumberFormat = "#,##0.00"; g.Font.Bold = True; g.Interior.Color = 255
        s.Range("G2").Formula = "=DATE(2024,3,5)"; s.Range("A8:C8").Merge(); s.Range("A1").AddComment("Check this")
        s.Range("H1").Validation.Add(3, 1, 1, "a,b"); s.Shapes.AddChart2(201, 51).Chart.SetSourceData(s.Range("A1:B5"))
        s.Activate(); x.ActiveWindow.SplitRow = 1; x.ActiveWindow.FreezePanes = True
        b.RemovePersonalInformation = True
        p = os.path.join(here, "..", "crates", "files", "tests", "made_by_excel.xlsx"); b.SaveAs(os.path.abspath(p), 51); b.Close(False); print("made")
    else:
        b = x.Workbooks.Open(sys.argv[2], ReadOnly=True); print("sheets", [s.Name for s in b.Worksheets], "names", [n.Name for n in b.Names])
        s = b.Worksheets(1); x.CalculateFull()
        for a in ["A1","A2","A3","A4","A5","A6","A7","C3","D3","C5","F1","F2","F3","F4","F5","F6"]: print(a, repr(s.Range(a).Text), s.Range(a).Formula2, "OLD ARRAY" if s.Range(a).HasArray else "")
        print("bold", s.Range("A1").Font.Bold, "merged", s.Range("A21").MergeArea.Address, "note", s.Range("A1").Comment.Text(), "link", s.Range("A2").Hyperlinks(1).Address, "rules", s.Range("C1").FormatConditions.Count, "width", s.Columns(2).Width, "row31 hidden", s.Rows(31).Hidden)
        b.Close(False)
finally: x.Quit()
