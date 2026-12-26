"""Encode real test-window frames at their measured presentation times. No tweened images."""
import json, subprocess, pathlib, os
from PIL import Image
p=pathlib.Path('build/v3')
times=json.loads((p/'present.json').read_text())
assert times and (p/'frames.bgra').stat().st_size==len(times)*1000*640*4
fps=60
import tomllib
version=tomllib.loads(pathlib.Path("Cargo.toml").read_text(encoding="utf-8"))["package"]["version"]
dest=p/f'StillMeter-{version}-motion.mp4'
cmd=['ffmpeg','-y','-v','error','-f','rawvideo','-pixel_format','bgra','-video_size','1000x640','-framerate',str(fps),'-i','-','-c:v','libx264','-preset','veryfast','-crf','14','-pix_fmt','yuv420p','-movflags','+faststart',str(dest)]
proc=subprocess.Popen(cmd,stdin=subprocess.PIPE)
with (p/'frames.bgra').open('rb') as f:
    count=0
    for k,t in enumerate(times):
        raw=f.read(1000*640*4)
        end=times[k+1] if k+1<len(times) else t+.67
        target=round((end-times[0])*fps)
        while count<target:
            proc.stdin.write(raw)
            count+=1
        if k in {0,3,6,len(times)//2,len(times)-1}:
            Image.frombytes('RGB',(1000,640),raw,'raw','BGRX').save(p/f'frame-{k}.png')
proc.stdin.close()
assert proc.wait()==0
subprocess.run(['ffmpeg','-v','error','-xerror','-i',str(dest),'-f','null','-'],check=True)
print(f"Source {len(times)} frames, output {count} frames at {fps} fps, {dest.stat().st_size} bytes")
