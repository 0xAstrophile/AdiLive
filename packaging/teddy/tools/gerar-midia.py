#!/usr/bin/env python3
"""Generate AdiLive's default Teddy character media (original code-drawn art).

Scenes (assets/videos/<scene>.mp4, vertical 720x1280, seamless loops):
  danca_loop  idle disco dance      comemoracao  gift celebration + confetti
  fala        talking (mouth)       bar          share toast
  boasvindas  welcome wave          moonwalk     like-storm moonwalk
Music (assets/musica/): disco-fundo.mp3 background loop, jingle.mp3 big-gift jingle.
All art/music is synthesized here; no upstream media is redistributed.
"""
import math, os, subprocess, wave, struct
from PIL import Image, ImageDraw

W, H, FPS, SEC = 720, 1280, 20, 6
ROOT = os.path.join(os.path.dirname(__file__), "..", "assets")
VID = os.path.join(ROOT, "videos"); MUS = os.path.join(ROOT, "musica")
os.makedirs(VID, exist_ok=True); os.makedirs(MUS, exist_ok=True)

def lerp(a, b, t): return tuple(int(a[i] + (b[i] - a[i]) * t) for i in range(3))

def background(d, t, hue):
    for y in range(0, H, 4):
        d.rectangle([0, y, W, y + 4], fill=lerp((18, 8, 44), (64, 10, 74), y / H))
    cx, cy = W // 2, 210  # disco ball
    for i in range(7):
        ang = t * 0.7 + i * math.pi / 3.5
        x2, y2 = cx + math.cos(ang) * 620, cy + abs(math.sin(ang)) * 760
        col = [(255, 80, 200), (80, 220, 255), (255, 210, 80), (140, 255, 140)][i % 4]
        d.polygon([(cx, cy), (x2 - 46, y2), (x2 + 46, y2)], fill=tuple(c // 5 for c in col))
    d.line([cx, 0, cx, cy - 78], fill=(200, 200, 220), width=4)
    d.ellipse([cx - 80, cy - 80, cx + 80, cy + 80], fill=(205, 215, 235))
    for r in range(-3, 4):
        d.arc([cx - 80, cy + r * 22 - 26, cx + 80, cy + r * 22 + 26], 0, 180, fill=(140, 155, 190), width=3)
        d.line([cx + r * 24, cy - 76, cx + r * 24, cy + 76], fill=(150, 165, 200), width=3)
    for i in range(46):  # sparkles
        x = (i * 173 + int(t * 30) * (i % 5 + 1)) % W; y = (i * 97) % 820
        s = 3 + (i % 3)
        d.polygon([(x, y - s), (x + s, y), (x, y + s), (x - s, y)], fill=(255, 240, 190))
    floor_y = 1010  # checkered dance floor
    for row in range(5):
        y0 = floor_y + row * 54; hh = 54
        for col in range(8):
            on = (row + col + int(t * 2)) % 2 == 0
            c = [(255, 70, 190), (70, 210, 255), (255, 200, 60), (120, 255, 160)][(row + col) % 4]
            d.rectangle([col * 90, y0, col * 90 + 90, y0 + hh], fill=c if on else (26, 16, 52))

def limb(d, x0, y0, x1, y1, w, col):
    d.line([x0, y0, x1, y1], fill=col, width=w)
    d.ellipse([x1 - w // 2, y1 - w // 2, x1 + w // 2, y1 + w // 2], fill=col)

def bear(d, t, scene):
    bounce = abs(math.sin(t * math.pi * 2)) * 26
    sway = math.sin(t * math.pi * 2) * 16
    if scene == "moonwalk":
        cx = W // 2 + math.sin(t * math.pi * 2 / SEC * 2) * 150; bounce = 6
    else:
        cx = W // 2 + sway
    hip_y = 880 - bounce; sh_y = 640 - bounce; head_y = 500 - bounce
    suit, fur, dark = (245, 245, 250), (168, 112, 66), (120, 76, 42)
    beat = math.sin(t * math.pi * 4)
    # legs
    if scene == "moonwalk":
        limb(d, cx - 40, hip_y, cx - 90, 1010, 52, suit); limb(d, cx + 40, hip_y, cx + 130, 1010, 52, suit)
        d.ellipse([cx - 140, 995, cx - 40, 1035], fill=(30, 30, 40)); d.ellipse([cx + 90, 995, cx + 195, 1035], fill=(30, 30, 40))
    else:
        step = beat * 55
        limb(d, cx - 40, hip_y, cx - 95 + step, 1005, 52, suit); limb(d, cx + 40, hip_y, cx + 95 - step, 1005, 52, suit)
        d.ellipse([cx - 150 + step, 990, cx - 45 + step, 1032], fill=(30, 30, 40))
        d.ellipse([cx + 45 - step, 990, cx + 150 - step, 1032], fill=(30, 30, 40))
    # torso: white suit + open shirt
    d.rounded_rectangle([cx - 118, sh_y - 30, cx + 118, hip_y + 40], 55, fill=suit)
    d.polygon([(cx - 52, sh_y - 24), (cx + 52, sh_y - 24), (cx, hip_y - 90)], fill=fur)
    d.polygon([(cx - 118, sh_y - 30), (cx - 30, sh_y - 10), (cx - 78, sh_y + 130)], fill=(225, 225, 238))
    d.polygon([(cx + 118, sh_y - 30), (cx + 30, sh_y - 10), (cx + 78, sh_y + 130)], fill=(225, 225, 238))
    # gold chain + medallion
    d.arc([cx - 46, sh_y - 6, cx + 46, sh_y + 92], 15, 165, fill=(255, 196, 40), width=7)
    d.ellipse([cx - 17, sh_y + 72, cx + 17, sh_y + 106], fill=(255, 205, 55), outline=(200, 150, 20), width=3)
    # arms per scene
    if scene == "comemoracao":
        up = abs(math.sin(t * math.pi * 4)) * 40
        limb(d, cx - 105, sh_y + 20, cx - 215, sh_y - 190 - up, 46, suit)
        limb(d, cx + 105, sh_y + 20, cx + 215, sh_y - 190 - (40 - up), 46, suit)
        limb(d, cx - 215, sh_y - 190 - up, cx - 225, sh_y - 225 - up, 34, fur)
        limb(d, cx + 215, sh_y - 230 + up, cx + 225, sh_y - 265 + up, 34, fur)
    elif scene == "boasvindas":
        wave = math.sin(t * math.pi * 6) * 38
        limb(d, cx + 105, sh_y + 20, cx + 205, sh_y - 165, 46, suit)
        limb(d, cx + 205, sh_y - 165, cx + 205 + wave, sh_y - 235, 34, fur)
        limb(d, cx - 105, sh_y + 20, cx - 185, sh_y + 150, 46, suit)
        limb(d, cx - 185, sh_y + 150, cx - 195, sh_y + 195, 34, fur)
    elif scene == "bar":
        limb(d, cx + 105, sh_y + 20, cx + 215, sh_y - 60, 46, suit)
        limb(d, cx + 215, sh_y - 60, cx + 235, sh_y - 105, 34, fur)
        gx, gy = cx + 238, sh_y - 150  # martini glass
        d.polygon([(gx - 44, gy), (gx + 44, gy), (gx, gy + 52)], fill=(190, 235, 255))
        d.line([gx, gy + 52, gx, gy + 92], fill=(220, 240, 255), width=5)
        d.line([gx - 30, gy + 94, gx + 30, gy + 94], fill=(220, 240, 255), width=5)
        d.ellipse([gx - 9, gy + 8, gx + 9, gy + 26], fill=(120, 200, 90))
        limb(d, cx - 105, sh_y + 20, cx - 190, sh_y + 140, 46, suit)
        limb(d, cx - 190, sh_y + 140, cx - 200, sh_y + 185, 34, fur)
    elif scene == "fala":
        g = math.sin(t * math.pi * 3) * 26
        limb(d, cx - 105, sh_y + 20, cx - 200, sh_y + 110 + g, 46, suit)
        limb(d, cx - 200, sh_y + 110 + g, cx - 215, sh_y + 155 + g, 34, fur)
        limb(d, cx + 105, sh_y + 20, cx + 200, sh_y + 110 - g, 46, suit)
        limb(d, cx + 200, sh_y + 110 - g, cx + 215, sh_y + 155 - g, 34, fur)
    else:  # dance / moonwalk: classic point pose alternating
        if beat >= 0:
            limb(d, cx + 105, sh_y + 20, cx + 225, sh_y - 215, 46, suit)
            limb(d, cx + 225, sh_y - 215, cx + 240, sh_y - 255, 34, fur)
            limb(d, cx - 105, sh_y + 20, cx - 215, sh_y + 165, 46, suit)
            limb(d, cx - 215, sh_y + 165, cx - 230, sh_y + 205, 34, fur)
        else:
            limb(d, cx - 105, sh_y + 20, cx - 225, sh_y - 215, 46, suit)
            limb(d, cx - 225, sh_y - 215, cx - 240, sh_y - 255, 34, fur)
            limb(d, cx + 105, sh_y + 20, cx + 215, sh_y + 165, 46, suit)
            limb(d, cx + 215, sh_y + 165, cx + 230, sh_y + 205, 34, fur)
    # head
    for ex in (-88, 88):
        d.ellipse([cx + ex - 42, head_y - 128, cx + ex + 42, head_y - 44], fill=fur)
        d.ellipse([cx + ex - 22, head_y - 108, cx + ex + 22, head_y - 64], fill=(226, 182, 140))
    d.ellipse([cx - 118, head_y - 118, cx + 118, head_y + 118], fill=fur)
    d.ellipse([cx - 62, head_y + 18, cx + 62, head_y + 112], fill=(232, 196, 152))  # muzzle
    d.ellipse([cx - 24, head_y + 26, cx + 24, head_y + 58], fill=(52, 34, 28))      # nose
    if scene == "fala":
        open_amt = 12 + abs(math.sin(t * math.pi * 7)) * 30
        d.ellipse([cx - 30, head_y + 66, cx + 30, head_y + 66 + open_amt], fill=(90, 40, 40))
        d.ellipse([cx - 18, head_y + 66 + open_amt * 0.55, cx + 18, head_y + 66 + open_amt], fill=(215, 120, 130))
    elif scene == "comemoracao":
        d.pieslice([cx - 42, head_y + 38, cx + 42, head_y + 118], 0, 180, fill=(90, 40, 40))
        d.rectangle([cx - 42, head_y + 38, cx + 42, head_y + 76], fill=(232, 196, 152))
        d.pieslice([cx - 42, head_y + 38, cx + 42, head_y + 118], 0, 180, fill=(90, 40, 40))
    else:
        d.arc([cx - 38, head_y + 40, cx + 38, head_y + 104], 15, 165, fill=(52, 34, 28), width=6)
    # sunglasses
    d.rounded_rectangle([cx - 104, head_y - 52, cx - 12, head_y + 4], 18, fill=(22, 22, 34))
    d.rounded_rectangle([cx + 12, head_y - 52, cx + 104, head_y + 4], 18, fill=(22, 22, 34))
    d.line([cx - 12, head_y - 34, cx + 12, head_y - 34], fill=(22, 22, 34), width=9)
    shine = int((t * 90) % 150)
    for ox in (-104, 12):
        x = cx + ox + shine
        if x < cx + ox + 84: d.line([x, head_y - 48, x + 16, head_y], fill=(120, 200, 255), width=7)

def confetti(d, t):
    cols = [(255, 80, 190), (80, 220, 255), (255, 210, 80), (140, 255, 140), (255, 120, 90)]
    for i in range(90):
        x = (i * 131) % W; y = int((i * 89 + t * 260) % H)
        d.rectangle([x, y, x + 12, y + 6], fill=cols[i % 5])

def hearts(d, t):
    for i in range(14):
        x = 70 + (i * 97) % 580; y = int(980 - ((t * 130 + i * 113) % 780)); s = 13 + (i % 3) * 5
        d.ellipse([x - s, y - s, x, y], fill=(255, 90, 150)); d.ellipse([x, y - s, x + s, y], fill=(255, 90, 150))
        d.polygon([(x - s, y - 2), (x + s, y - 2), (x, y + s + 8)], fill=(255, 90, 150))

SCENES = ["danca_loop", "comemoracao", "fala", "bar", "boasvindas", "moonwalk"]
for scene in SCENES:
    out = os.path.join(VID, scene + ".mp4")
    p = subprocess.Popen(["ffmpeg", "-y", "-f", "rawvideo", "-pix_fmt", "rgb24",
        "-s", f"{W}x{H}", "-r", str(FPS), "-i", "-", "-an", "-c:v", "libx264",
        "-pix_fmt", "yuv420p", "-crf", "23", "-preset", "medium",
        "-movflags", "+faststart", out], stdin=subprocess.PIPE,
        stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    for f in range(FPS * SEC):
        t = f / FPS
        img = Image.new("RGB", (W, H)); d = ImageDraw.Draw(img)
        background(d, t, scene); bear(d, t, scene)
        if scene == "comemoracao": confetti(d, t)
        if scene == "boasvindas": hearts(d, t)
        p.stdin.write(img.tobytes())
    p.stdin.close(); p.wait()
    print(scene, os.path.getsize(out))

# --- synthesized disco music + jingle (original, no samples) ---
SR = 44100
def synth(path, seconds, notes, bass, tempo=118):
    n = int(SR * seconds); buf = [0.0] * n; beat = 60 / tempo
    def add(start, dur, freq, amp, kind="sin"):
        s0 = int(start * SR)
        for i in range(int(dur * SR)):
            if s0 + i >= n: break
            ph = 2 * math.pi * freq * i / SR; env = math.exp(-3.2 * i / (dur * SR))
            v = math.sin(ph) + 0.35 * math.sin(2 * ph) if kind == "sin" else math.sin(ph)
            buf[s0 + i] += amp * env * v
    for i, f in enumerate(bass):
        if f: add(i * beat / 2, beat / 2, f, 0.42)
    for start, dur, f in notes:
        add(start, dur, f, 0.26)
    for i in range(int(seconds / (beat / 2))):  # hats + kick
        s0 = int(i * beat / 2 * SR)
        for j in range(900):
            if s0 + j < n: buf[s0 + j] += (0.10 if i % 2 else 0.05) * math.exp(-j / 160) * (1 if (j // 23) % 2 else -1)
        if i % 2 == 0:
            for j in range(5200):
                if s0 + j < n: buf[s0 + j] += 0.5 * math.exp(-j / 1500) * math.sin(2 * math.pi * (120 - j / 90) * j / SR)
    peak = max(abs(x) for x in buf) or 1
    wav = path + ".wav"
    with wave.open(wav, "wb") as w:
        w.setnchannels(1); w.setsampwidth(2); w.setframerate(SR)
        w.writeframes(b"".join(struct.pack("<h", int(max(-1, min(1, x / peak * 0.92)) * 32767)) for x in buf))
    subprocess.run(["ffmpeg", "-y", "-i", wav, "-codec:a", "libmp3lame", "-b:a", "128k", path],
                   stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, check=True)
    os.remove(wav); print(os.path.basename(path), os.path.getsize(path))

A1, C2, D2, E2, F2, G2 = 55.0, 65.41, 73.42, 82.41, 87.31, 98.0
bassline = [A1, 0, A1, 0, C2, 0, A1, 0, F2, 0, F2, 0, E2, 0, G2, 0] * 4
melody = [(i * 0.508, 0.42, f) for i, f in enumerate(
    [440, 523.25, 659.25, 523.25, 587.33, 523.25, 440, 392] * 4)]
synth(os.path.join(MUS, "disco-fundo.mp3"), 16.26, melody, bassline)
synth(os.path.join(MUS, "jingle.mp3"), 2.6,
      [(0, .5, 523.25), (.28, .5, 659.25), (.56, .5, 783.99), (.84, 1.4, 1046.5)],
      [C2, 0, E2, 0, G2, 0, C2 * 2, 0], tempo=132)
print("done")
