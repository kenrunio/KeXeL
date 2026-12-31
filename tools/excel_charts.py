"""Have Excel open a workbook of ours, list the charts it sees, and draw the sheet as one page."""
import sys, os, win32com.client as w
x = w.DispatchEx("Excel.Application"); x.Visible = False; x.DisplayAlerts = False; p = os.path.abspath(sys.argv[1]); out = p[:-5] + "_in_excel.pdf"
try:
    b = x.Workbooks.Open(p); s = b.Worksheets(1); print("repaired" if "Repaired" in x.Caption or "[Repaired]" in b.Name else "opened cleanly", "shapes", s.Shapes.Count, "names", b.Names.Count, "sparkline groups", s.Cells.SparklineGroups.Count)
    for h in s.Shapes:
        k = "picture"
        if h.HasChart:
            c = h.Chart; k = f"chart {c.ChartType}"
            try: k += f" series {c.SeriesCollection().Count}"
            except Exception as e: k += " (new kind)"
        print(h.Name.split()[-1], k, round(h.Left / .75), round(h.Top / .75), round(h.Width / .75), round(h.Height / .75))
    u = s.PageSetup; u.Orientation = 1; u.Zoom = False; u.FitToPagesWide = 1; u.FitToPagesTall = 1; s.ExportAsFixedFormat(0, out)
    if len(sys.argv) > 2: b.RemovePersonalInformation = True; s.Rows(3).Insert(); s.Range("B2").Value = 99; b.SaveAs(os.path.abspath(sys.argv[2]), 51)
    b.Close(False)
finally: x.Quit()
