"""Draws the program's icon. `python tools/make_icon.py` writes crates/app/icons/icon.png and icon.ico, and ui/logo.png for the File button;
`python tools/make_icon.py sheet out.png` draws every style side by side, to choose from."""
import sys
from PIL import Image, ImageDraw, ImageFont
S = 1024
G, DARK, MID, LIGHT, PALE, W = '#107c41', '#0b5a2f', '#21a366', '#33c481', '#d5eedf', '#ffffff'
def new(): im = Image.new('RGBA', (S, S), (0, 0, 0, 0)); return im, ImageDraw.Draw(im)
def tile(d, fill=G, m=56, r=190): d.rounded_rectangle([m, m, S - m, S - m], r, fill=fill)
def cells(cols, rows, x0, y0, x1, y1, gap):
    w, h = (x1 - x0 - gap * (cols - 1)) / cols, (y1 - y0 - gap * (rows - 1)) / rows
    return [[(x0 + c * (w + gap), y0 + r * (h + gap), x0 + c * (w + gap) + w, y0 + r * (h + gap) + h) for c in range(cols)] for r in range(rows)]
def font(n, bold=True): return ImageFont.truetype('C:/Windows/Fonts/segoeuib.ttf' if bold else 'C:/Windows/Fonts/segoeui.ttf', n)
def grid(cols, rows, pick=(0, 0)):
    """A green frame round white cells, one of them picked out."""
    im, d = new(); tile(d)
    for r, row in enumerate(cells(cols, rows, 176, 176, S - 176, S - 176, 64)):
        for c, q in enumerate(row): d.rounded_rectangle(q, 26, fill=LIGHT if (r, c) == pick else W)
    return im
def lines():
    """A solid green tile with white rules and one white cell: the most green."""
    im, d = new(); tile(d); k = cells(2, 3, 150, 150, S - 150, S - 150, 0)
    for y in (k[1][0][1], k[2][0][1]): d.line([150, y, S - 150, y], W, 34)
    d.line([S / 2, 150, S / 2, S - 150], W, 34); d.rounded_rectangle([150, 150, S - 150, S - 150], 40, outline=W, width=34)
    q = k[1][1]; d.rectangle([q[0] + 17, q[1] + 17, q[2] - 17, q[3] - 17], W); return im
def letter():
    """A white K on green, with a faint grid behind it."""
    im, d = new(); tile(d)
    for i in (1, 2): d.line([56, 56 + i * (S - 112) / 3, S - 56, 56 + i * (S - 112) / 3], DARK, 14)
    d.line([S / 2, 56, S / 2, S - 56], DARK, 14); f = font(680); b = d.textbbox((0, 0), 'K', font=f)
    d.text(((S - b[2] - b[0]) / 2, (S - b[3] - b[1]) / 2), 'K', W, f); return im
def bars():
    """Rising bars: a spreadsheet that draws charts."""
    im, d = new(); tile(d)
    for i in (1, 2, 3): d.line([150, 150 + i * 181, S - 150, 150 + i * 181], MID, 12)
    for i, h in enumerate((250, 430, 640)): x = 200 + i * 222; d.rounded_rectangle([x, S - 180 - h, x + 170, S - 180], 30, fill=W)
    return im
def sheet():
    """A white sheet with green headings and one selected cell."""
    im, d = new(); tile(d); d.rounded_rectangle([130, 130, S - 130, S - 130], 120, fill=W)
    d.rounded_rectangle([130, 130, S - 130, 330], 120, fill=LIGHT); d.rectangle([130, 250, S - 130, 330], LIGHT); d.rectangle([130, 330, 330, S - 250], PALE); d.rounded_rectangle([130, 330, 330, S - 130], 120, fill=PALE); d.rectangle([130, 330, 330, 450], PALE); d.rectangle([250, 330, 330, S - 130], PALE)
    for y in (330, 518, 706): d.line([130, y, S - 130, y], G, 14)
    for x in (330, 612): d.line([x, 130, x, S - 130], G, 14)
    d.rectangle([330, 518, 612, 706], outline=G, width=44); d.rectangle([584, 678, 644, 738], G); return im
def sigma():
    """A white sum sign on green."""
    im, d = new(); tile(d); f = font(700); b = d.textbbox((0, 0), 'Σ', font=f); d.text(((S - b[2] - b[0]) / 2, (S - b[3] - b[1]) / 2), 'Σ', W, f); return im
STYLES = [('1  Grid, 2 across 3 down', lambda: grid(2, 3)), ('2  Grid, 3 across 2 down', lambda: grid(3, 2)), ('3  White rules on green', lines), ('4  Letter K', letter), ('5  Chart bars', bars), ('6  Sheet with headings', sheet), ('7  Sum sign', sigma)]
CHOSEN = 5
if __name__ == '__main__':
    if len(sys.argv) > 2 and sys.argv[1] == 'sheet':
        n, big, gap = len(STYLES), 256, 40; out = Image.new('RGB', (gap + n * (big + gap), 470), '#f3f3f3'); d = ImageDraw.Draw(out)
        for i, (name, f) in enumerate(STYLES):
            im = f(); x = gap + i * (big + gap); out.paste(im.resize((big, big), Image.LANCZOS), (x, 30), im.resize((big, big), Image.LANCZOS)); d.text((x, 300), name, '#1a1a1a', font(19, False))
            for j, s in enumerate((48, 32, 16)): t = im.resize((s, s), Image.LANCZOS); out.paste(t, (x + j * 64, 350 + (48 - s)), t)
            d.text((x, 415), 'as on the taskbar, the title bar and in lists', '#666666', font(11, False))
        out.save(sys.argv[2])
    else:
        im = STYLES[int(sys.argv[1]) - 1 if len(sys.argv) > 1 else CHOSEN][1](); sizes = (16, 24, 32, 48, 64, 128, 256)
        # The same drawing at every size: each one is scaled from the full picture, none is redrawn.
        im.resize((256, 256), Image.LANCZOS).save('crates/app/icons/icon.png'); im.resize((256, 256), Image.LANCZOS).save('crates/app/icons/icon.ico', sizes=[(n, n) for n in sizes], append_images=[im.resize((n, n), Image.LANCZOS) for n in sizes[:-1]])
        im.resize((96, 96), Image.LANCZOS).save('crates/app/ui/logo.png')
