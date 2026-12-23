"""Build the StillMeter dial with paired vermilion horns. Run from the repository root."""
from pathlib import Path
import io
import struct

import pymupdf as fitz
from PIL import Image

root = Path(__file__).parent
sizes = (16, 20, 24, 32, 40, 48, 64, 256)


def icon(n):
    # Small Windows shell icons get heavier strokes and simpler silhouettes.
    tiny = n <= 24
    svg = [f'<svg xmlns="http://www.w3.org/2000/svg" width="{n}" height="{n}" viewBox="0 0 128 128">']

    def path(d, color):
        svg.append(f'<path d="{d}" fill="{color}"/>')

    def disk(r, color):
        svg.append(f'<circle cx="64" cy="73" r="{r}" fill="{color}"/>')

    green, cream, gold = "#0E3935", "#FFF5E0", "#F6C762"
    svg.append('<rect x="3" y="3" width="122" height="122" rx="30" fill="#71B6A5"/>')
    svg.append(f'<rect x="5.5" y="5.5" width="117" height="117" rx="27.5" fill="{green}"/>')
    if not tiny:
        path("M10 48 V34 Q10 10 34 10 H94 Q118 10 118 34 V48 C92 13 36 13 10 48Z", "#14463F")
    for transform in ("", ' transform="translate(128 0) scale(-1 1)"'):
        svg.append(f'<g{transform}>')
        if tiny:
            path("M46 48 Q15 35 29 10 Q31 23 46 26 L44 15 Q61 27 53 44Z", "#FF6658")
        else:
            path("M47 49 C46 37 20 36 29 10 C32 24 43 20 46 30 Q49 26 44 16 C57 24 59 37 52 46Z", "#E8443E")
            path("M29 10 C33 24 42 20 46 30 Q42 28 38 28 Q27 26 29 10Z", "#FF8D6B")
            path("M44 16 C58 23 61 38 51 47 C56 32 52 27 44 16Z", "#FF7662")
            path("M37 39 Q44 33 55 33 L55 37 Q47 37 40 43Z", gold)
        svg.append('</g>')
    if tiny:
        path("M98 48 A42 42 0 1 0 103 89 L87 83 A25 25 0 1 1 84 59Z", cream)
        path("M49 70 L112 51 L69 84 Q49 91 49 70Z", gold)
        disk(12, gold)
    else:
        path("M98 48 A42 42 0 1 0 103 89 Q105 82 98 80 Q93 79 90 85 A28.5 28.5 0 1 1 87 56 Q91 61 96 57 Q101 54 98 48Z", cream)
        path("M54 70 L111 53 Q113 53 112 55 L67 82 L49 83 Q47 83 48 81Z", gold)
        path("M67 82 L112 55 L72 72Z", "#DE8A39")
        disk(11, gold)
        disk(5, green)
        path("M103 93 Q104 102 111 104 Q104 106 103 115 Q101 106 95 104 Q101 102 103 93Z", gold)
    svg.append('</svg>')
    source = "".join(svg)
    if n == 256:
        (root / "needle.svg").write_bytes((source + "\n").encode("utf-8"))
    with fitz.open(stream=source.encode(), filetype="svg") as doc:
        pix = doc[0].get_pixmap(matrix=fitz.Matrix(6, 6), alpha=True)
        im = Image.open(io.BytesIO(pix.tobytes("png"))).convert("RGBA")
        return im.resize((n, n), Image.Resampling.LANCZOS)


frames={n:icon(n) for n in sizes}
frames[256].save(root/'needle.png')
header=struct.pack('<HHH',0,1,len(frames))
body=b''
for n,im in frames.items():
    if n>=128:
        buf=io.BytesIO()
        im.save(buf,format='PNG')
        blob=buf.getvalue()
    else:
        rgba=im.transpose(Image.Transpose.FLIP_TOP_BOTTOM)
        bits=rgba.tobytes('raw','BGRA')
        mask=b''.join(sum(int(rgba.getpixel((x,y))[3]<8) << (32*((n+31)//32)-1-x) for x in range(n)).to_bytes(4*((n+31)//32),'big') for y in range(n))
        blob=struct.pack('<IiiHHIIiiII',40,n,n*2,1,32,0,len(bits),0,0,0,0)+bits+mask
    header+=struct.pack('<BBBBHHII',n%256,n%256,0,0,1,32,len(blob),6+16*len(frames)+len(body))
    body+=blob
ico=root/'needle.ico'
ico.write_bytes(header+body)
with Image.open(ico) as src:
    assert src.ico.sizes()=={(n,n) for n in sizes}
    for n in sizes:
        frame=src.ico.getimage((n,n))
        assert frame.getpixel((0,0))[3]<10 and frame.getpixel((n//2,n//2))[3]>250
print('Verified ICO frames:',sizes)
