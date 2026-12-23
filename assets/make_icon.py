"""Generate the StillMeter open arc and needle. Run from project root with PyMuPDF and Pillow."""
from pathlib import Path
from math import radians,cos,sin
import io,struct,pymupdf as fitz
from PIL import Image
root=Path(__file__).parent
sizes=(16,20,24,32,40,48,64,256)
def icon(n):
    k=n/48
    x=n/2
    y=round(25*k) if n>=32 else n/2
    pad=max(0.6,2*k)
    rim=max(.75,.95*k)
    small=n<=24
    radius=13.35*k if n>16 else 4.45
    def point(i,sign=0):
        t=i/96
        a=radians((44 if small else 36)+(272 if small else 288)*t)
        thick=(2 if n==16 else 2.25 if n==20 else 2.65) if small else k*(5.2-2.4*t)
        r=radius+sign*thick/2
        return (x+r*cos(a),y+r*sin(a),thick/2)
    def circle(cx,cy,r,fill):
        return f'<circle cx="{cx:.4f}" cy="{cy:.4f}" r="{r:.4f}" fill="{fill}"/>'
    def tile(d,r,fill):
        return f'<rect x="{d}" y="{d}" width="{n-2*d}" height="{n-2*d}" rx="{r}" fill="{fill}"/>'
    jade='#F4F1E8'
    green='#123C35'
    gold='#D3AD56'
    outline=[point(i,1) for i in range(97)]+[point(i,-1) for i in reversed(range(97))]
    points=' '.join(f'{a:.4f},{b:.4f}' for a,b,_ in outline)
    needle=2 if n<=20 else 3 if n==24 else 4 if n==32 else 4.6*k
    left=x-(3.65*k if n>=40 else 0)
    right=x+15.5*k
    svg=f'<svg xmlns="http://www.w3.org/2000/svg" width="{n}" height="{n}" viewBox="0 0 {n} {n}">'
    svg+=tile(pad,10*k,'#77BFAE')+tile(pad+rim,max(.5,10*k-rim),green)
    svg+=f'<polygon points="{points}" fill="{jade}"/>'+circle(*point(0),jade)+circle(*point(96),jade)
    svg+=f'<rect x="{left}" y="{y-needle/2}" width="{right-left}" height="{needle}" fill="{gold}"/>'
    svg+=circle(left,y,needle/2,gold)+circle(right,y,needle/2,gold)
    if n>=40:svg+=circle(x,y,4.25*k,gold)+circle(x,y,1.55*k,green)
    svg+='</svg>'
    if n==48:(root/'needle.svg').write_text(svg+'\n')
    with fitz.open(stream=svg.encode(),filetype='svg') as doc:
        pix=doc[0].get_pixmap(matrix=fitz.Matrix(5,5),alpha=True)
        im=Image.open(io.BytesIO(pix.tobytes('png'))).convert('RGBA').resize((n,n),Image.Resampling.LANCZOS)
    return im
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
