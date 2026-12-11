#!/usr/bin/env python3
"""Fall of the Reich: slices a concept sheet (7 rows x 8 cols, guard frame order) into 49 Wolf3D
sprite chunks (64x64, palette-indexed, transparent). Library + CLI preview.
  fotr_sprites.py <sheet.jpeg> <out_preview.png>
Sheet order: row0 stand(8 dirs), rows1-4 walk W1..W4, row5 pain1,die1,die2,die3,dead,-,-,pain2, row6 shoot x3."""
import sys, struct
import numpy as np
from PIL import Image, ImageFilter

PAL = None
BASE = None
def load_palette(path):
    global PAL
    raw = np.frombuffer(open(path, 'rb').read(), dtype=np.uint8).reshape(256, 3).astype(int)
    PAL = (raw << 2) | (raw >> 4)
    global BASE
    BASE = PAL.copy()
    return PAL

ALLOWED = None
def set_allowed_from_vswap(vswap_path, first=50, last=98, min_count=12):
    """Restrict colours to the ones the original guard sprites use (authentic, flat look)."""
    global ALLOWED
    d = open(vswap_path, 'rb').read()
    n, ss, sn = struct.unpack('<HHH', d[:6])
    offs = struct.unpack('<%dI' % n, d[6:6 + 4 * n]); lens = struct.unpack('<%dH' % n, d[6 + 4 * n:6 + 6 * n])
    cnt = np.zeros(256, dtype=int)
    for k in range(first, last + 1):
        f = decode_sprite(d[offs[ss + k]:offs[ss + k] + lens[ss + k]])
        for v in f[f >= 0]: cnt[v] += 1
    ALLOWED = cnt >= min_count

def usable_palette():
    # never quantize to the magenta/purple family (it is the keyed background)
    bad = (PAL[:, 0] > PAL[:, 1] + 30) & (PAL[:, 2] > PAL[:, 1] + 30)
    p = PAL.copy(); p[bad] = 10 ** 4
    if ALLOWED is not None: p[~ALLOWED] = 10 ** 4
    return p

def cell_boxes(w, h, cols=8, rows=7):
    return [[(round(c * w / cols) + 4, round(r * h / rows) + 4, round((c + 1) * w / cols) - 4, round((r + 1) * h / rows) - 4)
             for c in range(cols)] for r in range(rows)]

def key_mask(rgb):
    r, g, b = rgb[..., 0].astype(int), rgb[..., 1].astype(int), rgb[..., 2].astype(int)
    bg = (r > g + 40) & (b > g + 40) & (abs(r - b) < 60) & (g < 110)
    white = (rgb.min(axis=2) > 215)
    return ~(bg | white)

def frame_for_cell(cell, scale, baseline=63):
    """cell: RGB array -> 64x64 palette-index array (-1 = transparent)."""
    fg = key_mask(cell)
    if not fg.any(): return np.full((64, 64), -1, dtype=np.int16)
    # drop 1px fringe
    m = Image.fromarray((fg * 255).astype(np.uint8)).filter(ImageFilter.MinFilter(3))
    fg = np.array(m) > 0
    ys, xs = np.where(fg)
    y1 = ys.max() + 1
    cx = cell.shape[1] / 2
    im = Image.fromarray(cell).filter(ImageFilter.MedianFilter(5))
    nw, nh = max(1, round(cell.shape[1] * scale)), max(1, round(cell.shape[0] * scale))
    sm = im.resize((nw, nh), Image.LANCZOS)
    sm = sm.filter(ImageFilter.UnsharpMask(radius=0.7, percent=40, threshold=6))   # crisp edges like hand-drawn pixel art
    small = np.array(sm).astype(int)
    small = np.clip((small - 120) * 1.12 + 128, 0, 255).astype(int)                 # a little more contrast
    sfg = np.array(Image.fromarray((fg * 255).astype(np.uint8)).resize((nw, nh), Image.BOX)) > 140
    out = np.full((64, 64), -1, dtype=np.int16)
    oy = baseline + 1 - round(y1 * scale)          # bbox bottom -> baseline
    ox = 32 - nw // 2
    d = ((small[:, :, None, :] - usable_palette()[None, None, :, :]) ** 2).sum(axis=3)
    pink = (small[..., 0] > small[..., 1] + 25) & (small[..., 2] > small[..., 1] + 25)
    small = np.where(pink[..., None], np.array([190, 190, 190]), small)   # rank chevron: silver, not purple fringe
    d = ((small[:, :, None, :] - usable_palette()[None, None, :, :]) ** 2).sum(axis=3)
    up = usable_palette()
    sat = lambda a: a.max(axis=-1) - a.min(axis=-1)
    neutral = (sat(PAL) < 24) & (up[:, 0] < 1000)          # grey ramp entries
    neutral |= (sat(PAL) < 24) & (PAL.max(axis=1) > 40)     # include palette greys the guards do not use
    d_n = np.where(neutral[None, None, :], d, 10 ** 9).argmin(axis=2)
    d_c = np.where(neutral[None, None, :], 10 ** 9, d).argmin(axis=2)
    idx = np.where(sat(small) < 16, d_n, d_c)
    for y in range(nh):
        for x in range(nw):
            if sfg[y, x]:
                X, Y = x + ox, y + oy
                if 0 <= X < 64 and 0 <= Y < 64: out[Y, X] = idx[y, x]
    return cleanup(out)

def cleanup(f):
    """Remove speckle: a pixel that disagrees with nearly all neighbours takes their majority colour;
    lone opaque pixels disappear."""
    for _ in range(3):
        g = f.copy()
        for y in range(1, 63):
            for x in range(1, 63):
                nb = [f[y + dy, x + dx] for dy in (-1, 0, 1) for dx in (-1, 0, 1) if dy or dx]
                vals, c = np.unique(nb, return_counts=True)
                m = vals[c.argmax()]
                if f[y, x] != m and c.max() >= 4 and nb.count(f[y, x]) <= 2: g[y, x] = m
        f = g
    return f

def make_frames(sheet_path, figure_px=48):
    im = np.array(Image.open(sheet_path).convert('RGB'))
    h, w, _ = im.shape
    boxes = cell_boxes(w, h)
    # one scale for everything, from the standing front frame height
    x0, y0, x1, y1 = boxes[0][0]
    ys = np.where(key_mask(im[y0:y1, x0:x1]).any(axis=1))[0]
    scale = figure_px / (ys.max() - ys.min() + 1)
    def get(r, c):
        x0, y0, x1, y1 = boxes[r][c]
        return frame_for_cell(im[y0:y1, x0:x1], scale)
    frames = [get(0, c) for c in range(8)]
    for r in range(1, 5): frames += [get(r, c) for c in range(8)]
    frames += [get(5, 0), get(5, 1), get(5, 2), get(5, 3), get(5, 7), get(5, 4)]   # pain1 die1 die2 die3 pain2 dead
    frames += [get(6, 0), get(6, 1), get(6, 2)]                                    # shoot1 shoot2 shoot3
    assert len(frames) == 49
    return frames

def make_frames_recolor(chunks, sprite_start, ramp, navy, first=50, last=98):
    """Gefreiter = the original guard's 49 crisp frames with the brown tunic recoloured field-grey."""
    lum = lambda c: 0.3 * c[0] + 0.59 * c[1] + 0.11 * c[2]
    greys = list(ramp)                                   # the mod's field-grey ramp (new palette entries)
    remap = {}
    for i in range(199, 224):                            # tunic ramp (skin is restored below where it belongs)
        l = lum(BASE[i]) * 0.92
        remap[i] = min(greys, key=lambda g: abs(lum(PAL[g]) - l))
    out = []
    for k in range(first, last + 1):
        f = decode_sprite(chunks[sprite_start + k]).copy()
        back = (k - first) < 40 and (k - first) % 8 in (4, 5)      # facing away: no face to keep
        for src, dst in remap.items():
            if src >= 207: f[f == src] = dst
            elif src < 201:                                   # light tan: tunic highlight below the face, face skin above
                m = (f == src); m[:32, :] = m[:32, :] & ((k - first >= 41) or back)
                f[m] = dst
        # light tunic highlights share the skin ramp: keep skin only on the head and on small blobs at the silhouette (hands)
        skin = (f >= 201) & (f <= 206)
        seen = np.zeros_like(skin)
        for y0 in range(64):
            for x0 in range(64):
                if not skin[y0, x0] or seen[y0, x0]: continue
                comp, st, edge = [], [(y0, x0)], False
                seen[y0, x0] = True
                while st:
                    y, x = st.pop(); comp.append((y, x))
                    for dy in (-1, 0, 1):
                        for dx in (-1, 0, 1):
                            ny, nx = y + dy, x + dx
                            if not (0 <= ny < 64 and 0 <= nx < 64): edge = True; continue
                            if f[ny, nx] < 0: edge = True
                            elif skin[ny, nx] and not seen[ny, nx]: seen[ny, nx] = True; st.append((ny, nx))
                top, bot = min(c[0] for c in comp), max(c[0] for c in comp)
                keep = (bot <= 31 and k - first not in (41, 42, 43, 44, 45) and not back)    # face/neck only; hands become gloves
                if not keep:
                    for (y, x) in comp: f[y, x] = remap[int(f[y, x])]
        blues = [i for i in range(256) if BASE[i][2] > BASE[i][0] + 60 and BASE[i][2] > BASE[i][1] + 60 and i not in navy and i not in greys]
        for y in range(64):
            for x in range(64):
                v = int(f[y, x])
                if v in blues:
                    if y <= 31 and k - first < 41: f[y, x] = 31                               # eyes: dark, as in the concept
                    else:                                                                   # boots: dark navy
                        t = BASE[v][2] * 0.7
                        f[y, x] = min(navy, key=lambda bi: abs(int(PAL[bi][2]) - t))
        # any orange left below the face (stray tunic shades, hands) becomes grey
        for y in range(64):
            for x in range(64):
                v = int(f[y, x])
                if v < 0 or v in greys or v in navy or (y <= 31 and not back and k - first not in (41, 42, 43, 44, 45)): continue
                r, g, b = (int(c) for c in BASE[v])
                if r > g + 10 and r > b + 25 and r > 40 and not (r > 200 and g > 170) and not (g < 50 and b < 50):    # orange/brown hue, not blood or hair
                    l = 0.3 * r + 0.59 * g + 0.11 * b
                    f[y, x] = min(greys, key=lambda gi: abs(lum(PAL[gi]) - l * 0.92))
        out.append(f)
    return out

def encode_sprite(f):
    """64x64 index array (-1 transparent) -> Wolf3D sprite chunk (compiled-scaler-free format used by the port)."""
    cols = [x for x in range(64) if (f[:, x] >= 0).any()]
    if not cols: return struct.pack('<HH', 0, 0) + struct.pack('<H', 0) + struct.pack('<HHH', 0, 0, 0)[:0] + b'\0\0'
    left, right = cols[0], cols[-1]
    n = right - left + 1
    runs = []
    for x in range(left, right + 1):
        col, y, rr = f[:, x], 0, []
        while y < 64:
            if col[y] >= 0:
                s = y
                while y < 64 and col[y] >= 0: y += 1
                rr.append((s, y))
            else: y += 1
        runs.append(rr)
    post_bytes = sum(len(r) * 6 + 2 for r in runs)
    pix_base = 4 + n * 2 + post_bytes
    pix = bytearray(); posts = bytearray(); offs = []
    for x, rr in zip(range(left, right + 1), runs):
        offs.append(4 + n * 2 + len(posts))
        for (s, e) in rr:
            corr = pix_base + len(pix) - s
            posts += struct.pack('<HhH', e * 2, corr, s * 2)
            pix += bytes(int(v) for v in f[s:e, x])
        posts += b'\0\0'
    return struct.pack('<HH', left, right) + b''.join(struct.pack('<H', o) for o in offs) + bytes(posts) + bytes(pix)

def decode_sprite(ch):
    left, right = struct.unpack('<HH', ch[:4]); out = np.full((64, 64), -1, dtype=np.int16)
    for x in range(left, right + 1):
        p = struct.unpack('<H', ch[4 + (x - left) * 2:6 + (x - left) * 2])[0]
        while True:
            end = struct.unpack('<H', ch[p:p + 2])[0]
            if end == 0: break
            corr, start = struct.unpack('<hH', ch[p + 2:p + 6]); p += 6
            for y in range(start // 2, end // 2): out[y, x] = ch[corr + y]
    return out

def preview(frames, path, cols=8):
    rows = (len(frames) + cols - 1) // cols
    img = np.zeros((rows * 64, cols * 64, 3), dtype=np.uint8); img[:] = (150, 0, 150)
    for i, f in enumerate(frames):
        r, c = divmod(i, cols)
        for y in range(64):
            for x in range(64):
                if f[y, x] >= 0: img[r * 64 + y, c * 64 + x] = PAL[f[y, x]]
    Image.fromarray(img).resize((cols * 64 * 3, rows * 64 * 3), Image.NEAREST).save(path)

if __name__ == '__main__':
    load_palette(__file__.rsplit('/', 2)[0] + '/src/gamepal.bin')
    set_allowed_from_vswap(sys.argv[3] if len(sys.argv) > 3 else '/home/pauljr/Dev/webwolf/shareware/installed/VSWAP.WL1')
    fr = make_frames(sys.argv[1])
    assert all((decode_sprite(encode_sprite(f)) == f).all() for f in fr), 'encode/decode mismatch'
    preview(fr, sys.argv[2]); print('ok', len(fr))
