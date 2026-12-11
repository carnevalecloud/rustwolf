#!/usr/bin/env python3
"""Fall of the Reich mod builder.

  fotr_build.py <base_data_dir> [out_dir]      (default out_dir: mods/fotr next to this repo)

Reads the base game's VSWAP/MAPHEAD/GAMEMAPS (shareware .WL1 or full .WL6), and writes replacement copies into the mod
folder with: the 49 Gefreiter sprites appended to the sprite pages and Episode 1 Level 1 ("Breakout") replaced.
The base game's data is never modified, and the generated files are not meant to be redistributed.
"""
import os, sys, struct, glob
import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import fotr_sprites as FS

N = 64

# ------------------------------------------------------------------ level 1: Breakout
class Lvl:
    def __init__(s):
        s.p0 = np.ones((N, N), dtype=np.int32)       # 1 = default wall
        s.p1 = np.zeros((N, N), dtype=np.int32)
        s.floor = np.zeros((N, N), dtype=bool)
        s.rooms = []
    def room(s, x0, y0, x1, y1, wall=1, wall2=None):
        """Carve a floor rectangle and paint the ring around it."""
        for y in range(y0, y1 + 1):
            for x in range(x0, x1 + 1): s.floor[y, x] = True
        s.rooms.append((x0, y0, x1, y1, wall, wall2 if wall2 else wall))
    def ring(s, x0, y0, x1, y1, a, b=None):
        b = b or a
        for x in range(x0 - 1, x1 + 2):
            for y in (y0 - 1, y1 + 1):
                if not s.floor[y, x]: s.p0[y, x] = a if (x + y) % 2 == 0 else b
        for y in range(y0 - 1, y1 + 2):
            for x in (x0 - 1, x1 + 1):
                if not s.floor[y, x]: s.p0[y, x] = a if (x + y) % 2 == 0 else b
    def door(s, x, y, vertical, lock=0):
        s.floor[y, x] = True
        s.p0[y, x] = 90 + 2 * lock + (0 if vertical else 1)
    def wall(s, x, y, tex): s.p0[y, x] = tex
    def obj(s, x, y, v): s.p1[y, x] = v

def build_level():
    L = Lvl()
    # --- cell block (blue stone)
    L.room(6, 50, 29, 51)                                   # corridor K1
    cells = [(6, 9), (11, 14), (16, 19), (21, 24)]
    for (a, b) in cells: L.room(a, 53, b, 56)
    # --- supply room off the corridor
    L.room(8, 42, 13, 47)
    # --- guardroom, hall, library, armory, exit hall, secret closet
    L.room(31, 45, 40, 52)                                  # G1
    L.room(42, 47, 45, 49)                                  # secret closet
    L.room(24, 32, 46, 42)                                  # hall
    L.floor[43, 36] = True                                  # vestibule
    L.room(29, 24, 41, 30)                                  # library
    L.room(48, 32, 56, 41)                                  # armory
    L.room(12, 34, 22, 40)                                  # exit hall
    L.room(43, 26, 46, 28)                                  # library secret closet (east alcove)

    # walls: textures per area
    for (x0, y0, x1, y1, w, w2) in L.rooms: pass
    def ringroom(r, a, b=None): L.ring(*r, a, b)
    ringroom((6, 50, 29, 51), 8, 9)
    for (a, b) in cells: ringroom((a, 53, b, 56), 8, 9)
    ringroom((8, 42, 13, 47), 2, 1)
    ringroom((31, 45, 40, 52), 17, 17)
    ringroom((42, 47, 45, 49), 2, 1)
    ringroom((24, 32, 46, 42), 1, 2)
    ringroom((29, 24, 41, 30), 12, 12)
    ringroom((48, 32, 56, 41), 27, 2)
    ringroom((12, 34, 22, 40), 1, 2)
    ringroom((43, 26, 46, 28), 2, 1)
    # cell fronts are barred
    for (a, b) in cells:
        for x in range(a, b + 1): L.wall(x, 52, 5 if (x - a) % 2 == 0 else 7)
    # doors
    for (a, b) in cells: L.door(a + 1, 52, False)
    L.door(10, 49, False)                                   # supply room (door in K1's north wall at x=10)
    for y in range(48, 49): L.floor[y, 10] = True           # short stub from supply room down to the door
    L.door(30, 50, True)                                    # K1 -> guardroom
    L.door(36, 44, False)                                   # guardroom -> hall
    L.door(35, 31, False)                                   # hall -> library
    L.door(47, 37, True, 2)                                 # hall -> armory: silver key
    L.door(23, 37, True, 1)                                 # hall -> exit hall: gold key
    L.door(42, 27, True)                                    # library -> alcove (east wall)
    # elevator switch on the exit hall's west wall
    L.wall(11, 37, 21)
    # secret pushwalls: guardroom east wall -> closet
    L.wall(41, 48, 2); L.obj(41, 48, 98)

    # ---------------- objects
    L.obj(7, 54, 19)                                        # player start, facing north (cell 1)
    # cells
    L.obj(12, 55, 47)                                       # food in cell 2 (47 = tile for static 24)
    L.obj(17, 55, 29)                                       # dog food in cell 3
    L.obj(22, 54, 124)                                      # dead guard in cell 4
    L.obj(23, 55, 49)                                       # clip
    L.obj(8, 55, 45)                                        # bed in cell 1 (45 = static 22)
    # corridor: lamp + a guard waiting at the east door
    L.obj(20, 50, 26)
    L.obj(28, 51, 108 + 2)                                  # guard (stand, facing west) near K1 east end
    L.obj(26, 50, 26)
    # supply room
    for (x, y, v) in [(9, 43, 48), (12, 43, 49), (9, 46, 49), (12, 46, 47), (11, 44, 35 + 23)]: L.obj(x, y, v)
    # guardroom
    L.obj(35, 48, 25)
    L.obj(33, 46, 26); L.obj(39, 46, 26)
    L.obj(38, 50, 24)
    L.obj(37, 47, 108 + 2)                                  # guard
    L.obj(34, 51, 108 + 1 + 36)                             # (medium+) guard
    L.obj(39, 51, 108 + 3 + 72)                             # (hard) guard
    L.obj(32, 47, 270 + 0)                                  # first Gefreiter, standing, facing east
    # closet treasure
    for (x, y, v) in [(43, 47, 52), (44, 47, 53), (43, 49, 54), (44, 49, 55), (45, 48, 56)]: L.obj(x, y, v)
    # hall: columns, lamps, patrols
    for (x, y) in [(30, 35), (30, 39), (40, 35), (40, 39), (35, 37)]: L.obj(x, y, 30)
    L.obj(26, 36, 27); L.obj(44, 36, 27); L.obj(35, 34, 27)
    L.obj(25, 38, 48); L.obj(45, 40, 49)
    L.obj(25, 33, 90); L.obj(45, 33, 96); L.obj(45, 41, 94); L.obj(25, 41, 92)   # patrol corners (clockwise)
    L.obj(34, 33, 274 + 0)                                  # Gefreiter patrol, east
    L.obj(36, 41, 112 + 2)                                  # guard patrol, west
    L.obj(30, 33, 148)                              # (medium+) guard patrol east
    # library
    for (x, y) in [(31, 25), (31, 29), (39, 29)]: L.obj(x, y, 25)
    L.obj(35, 26, 27); L.obj(40, 25, 44)                    # silver key
    L.obj(33, 28, 270 + 3)                                  # Gefreiter, facing south
    L.obj(38, 27, 270 + 2)                                  # Gefreiter, facing west
    L.obj(36, 25, 116 + 3)                                  # officer
    L.obj(30, 29, 48)
    # library alcove (east of the library) with a one-way shortcut feel: ammo and a cross
    L.obj(44, 27, 52); L.obj(45, 27, 49)
    # armory
    L.obj(54, 36, 50)                                       # machine gun
    for (x, y) in [(50, 33), (50, 40), (55, 40)]: L.obj(x, y, 49)
    L.obj(55, 33, 43)                                       # gold key
    for (x, y) in [(52, 34), (52, 39)]: L.obj(x, y, 58)  # barrels
    L.obj(53, 37, 108 + 2); L.obj(51, 36, 270 + 0); L.obj(49, 33, 108 + 3 + 36)
    L.obj(56, 41, 134)                              # dog (stand)
    # exit hall
    L.obj(14, 35, 26); L.obj(14, 39, 26); L.obj(20, 35, 31); L.obj(20, 39, 31)
    L.obj(17, 37, 270 + 0); L.obj(19, 36, 108 + 3); L.obj(19, 38, 108 + 1)
    L.obj(13, 40, 48); L.obj(22, 34, 49)
    return L

def areas_and_validate(L):
    p0 = L.p0.copy()
    solid = (p0 < 90) & (~L.floor)
    pushwalls = {(x, y) for y in range(N) for x in range(N) if L.p1[y, x] == 98}
    area = -np.ones((N, N), dtype=np.int32)
    doors = {(x, y) for y in range(N) for x in range(N) if 90 <= p0[y, x] <= 101}
    n = 0
    for y in range(N):
        for x in range(N):
            if L.floor[y, x] and (x, y) not in doors and area[y, x] < 0:
                st = [(x, y)]; area[y, x] = n
                while st:
                    cx, cy = st.pop()
                    for dx, dy in ((1, 0), (-1, 0), (0, 1), (0, -1)):
                        nx, ny = cx + dx, cy + dy
                        if 0 <= nx < N and 0 <= ny < N and L.floor[ny, nx] and (nx, ny) not in doors and area[ny, nx] < 0:
                            area[ny, nx] = n; st.append((nx, ny))
                n += 1
    # a pushwall tile joins the area of the cell in front of it (the closet shares it)
    return area, n

def finish(L):
    area, n = areas_and_validate(L)
    assert n <= 36, f'too many areas: {n}'
    # pushwall closet: give closet the guardroom's area
    for (x, y) in [(x, y) for y in range(N) for x in range(N) if L.p1[y, x] == 98]:
        pass
    closet = area[48, 43]; guard = area[48, 40]
    area[area == closet] = guard
    out = L.p0.copy()
    for y in range(N):
        for x in range(N):
            if L.floor[y, x] and not (90 <= L.p0[y, x] <= 101): out[y, x] = 107 + area[y, x]
    # doors keep their door tile
    for y in range(N):
        for x in range(N):
            if L.floor[y, x] and 90 <= L.p0[y, x] <= 101: out[y, x] = L.p0[y, x]
    # the level border must be solid
    assert (out[0] < 90).all() and (out[:, 0] < 90).all()
    return out, area

def ascii_dump(L, out):
    ch = {}
    rows = []
    for y in range(N):
        r = ''
        for x in range(N):
            t, o = out[y, x], L.p1[y, x]
            if o in (19, 20, 21, 22): c = '@'
            elif o == 98: c = 'P'
            elif 270 <= o <= 277: c = 'G'
            elif 108 <= o <= 259: c = 'e'
            elif o == 43 or o == 44: c = 'K'
            elif 52 <= o <= 56: c = '$'
            elif 23 <= o < 90: c = 'o'
            elif t == 21: c = 'E'
            elif 90 <= t <= 101: c = '|' if t % 2 == 0 else '-'
            elif t < 90: c = '#'
            else: c = '.'
            r += c
        rows.append(r)
    return '\n'.join(rows)

def reach_check(L, out):
    """BFS from start; keys unlock doors in order. Everything in objects must be reachable."""
    start = tuple(int(v) for v in np.argwhere((L.p1 >= 19) & (L.p1 <= 22))[0][::-1])
    have = set(); changed = True
    seen = set()
    while changed:
        changed = False
        st = [start]; seen = {start}
        while st:
            x, y = st.pop()
            for dx, dy in ((1, 0), (-1, 0), (0, 1), (0, -1)):
                nx, ny = x + dx, y + dy
                if not (0 <= nx < N and 0 <= ny < N) or (nx, ny) in seen: continue
                t = out[ny, nx]
                if t < 90 and not L.floor[ny, nx] and L.p1[ny, nx] != 98: continue   # a pushwall can be opened
                if 92 <= t <= 93 and 'gold' not in have: continue
                if 94 <= t <= 95 and 'silver' not in have: continue
                seen.add((nx, ny)); st.append((nx, ny))
        for (x, y) in seen:
            if L.p1[y, x] == 43 and 'gold' not in have: have.add('gold'); changed = True
            if L.p1[y, x] == 44 and 'silver' not in have: have.add('silver'); changed = True
    # pushwall secrets: reachable if the wall's front cell is reachable
    for y in range(N):
        for x in range(N):
            if L.p1[y, x] == 98:
                if not any((x + dx, y + dy) in seen for dx, dy in ((1, 0), (-1, 0), (0, 1), (0, -1))): raise SystemExit(f'pushwall at {(x,y)} unreachable')
    # push-wall interiors are reached only through the wall: add the closet cells
    missing = []
    for y in range(N):
        for x in range(N):
            o = L.p1[y, x]
            if (23 <= o < 98 or 108 <= o <= 277 or o == 124) and L.floor[y, x] and (x, y) not in seen: missing.append((x, y, int(o)))
    elev = [(x, y) for y in range(N) for x in range(N) if out[y, x] == 21]
    ok = any((x + dx, y + dy) in seen for (x, y) in elev for dx, dy in ((1, 0), (-1, 0), (0, 1), (0, -1)))
    return missing, ok, have

# ------------------------------------------------------------------ data file writers
def carmack_escape(words):
    """Carmack stream with no compression, only escapes for words whose high byte is 0xA7/0xA8."""
    out = bytearray()
    for w in words:
        if (w >> 8) in (0xA7, 0xA8): out += struct.pack('<H', w & 0xFF00) + bytes([w & 0xFF])
        else: out += struct.pack('<H', w)
    return bytes(out)

def rlew_compress(arr, tag):
    words = [int(v) for v in arr.reshape(-1)]
    out = [len(words) * 2]
    i = 0
    while i < len(words):
        j = i
        while j < len(words) and words[j] == words[i] and j - i < 0xFFFF: j += 1
        run = j - i
        if run >= 3 or words[i] == tag: out += [tag, run, words[i]]; i = j
        else: out.append(words[i]); i += 1
    return out

def plane_chunk(arr, tag):
    rl = rlew_compress(arr, tag)
    return struct.pack('<H', len(rl) * 2) + carmack_escape(rl)

def write_maps(base_dir, out_dir, level_p0, level_p1, name):
    ext = None
    for e in ('WL1', 'WL6', 'wl1', 'wl6'):
        if os.path.exists(os.path.join(base_dir, f'MAPHEAD.{e}')): ext = e; break
    assert ext, 'MAPHEAD not found'
    head = bytearray(open(os.path.join(base_dir, f'MAPHEAD.{ext}'), 'rb').read())
    data = bytearray(open(os.path.join(base_dir, f'GAMEMAPS.{ext}'), 'rb').read())
    tag = struct.unpack('<H', head[:2])[0]
    planes = [plane_chunk(level_p0, tag), plane_chunk(level_p1, tag), plane_chunk(np.zeros((N, N), dtype=np.int32), tag)]
    pos = len(data) + 38
    starts = []
    for c in planes: starts.append(pos); pos += len(c)
    hdr = struct.pack('<3I3HHH', *starts, *[len(c) for c in planes], N, N) + name.encode().ljust(16, b'\0')[:16]
    # (the format is: 3 x u32 plane offsets, 3 x u16 lengths, u16 width, u16 height, 16-byte name)
    assert len(hdr) == 38, len(hdr)
    new_off = len(data)
    data += hdr + b''.join(planes)
    struct.pack_into('<I', head, 2, new_off)
    os.makedirs(out_dir, exist_ok=True)
    open(os.path.join(out_dir, f'MAPHEAD.{ext}'), 'wb').write(head)
    open(os.path.join(out_dir, f'GAMEMAPS.{ext}'), 'wb').write(data)
    return ext

# New palette entries (indices of colours nothing in the base game uses or needs) for the Gefreiter's concept-art colours.
FREE = [81, 85, 87, 169, 177, 181, 255, 175, 86, 167, 178, 173, 133, 82, 170]
FELDGRAU = [(46, 48, 45), (60, 62, 58), (74, 76, 72), (88, 91, 86), (102, 106, 100), (118, 122, 115), (136, 140, 132), (156, 160, 152)]
NAVY = [(12, 8, 60), (16, 12, 90), (22, 18, 120)]

def new_palette(base_pal6):
    pal = bytearray(base_pal6)
    cols = FELDGRAU + NAVY
    for idx, c in zip(FREE, cols):
        for j in range(3): pal[idx * 3 + j] = c[j] >> 2
    return bytes(pal), FREE[:len(FELDGRAU)], FREE[len(FELDGRAU):len(cols)]

def remap_replaced(chunks, sprite_start, sound_start, base_pal8, replaced):
    """Pixels of the repurposed entries (rare, mostly stray magenta/neon shades) go to the nearest other colour."""
    keep = [i for i in range(256) if i not in replaced]
    lut = np.arange(256)
    for r in replaced:
        lut[r] = min(keep, key=lambda i: ((base_pal8[i] - base_pal8[r]) ** 2).sum())
    out = []
    for i, c in enumerate(chunks):
        if i < sprite_start and len(c) == 4096:
            out.append(bytes(lut[np.frombuffer(c, dtype=np.uint8)].astype(np.uint8)))
        elif sprite_start <= i < sound_start and len(c) >= 8:
            f = FS.decode_sprite(c); m = f >= 0
            if np.isin(f[m], list(replaced)).any(): f[m] = lut[f[m]]; out.append(FS.encode_sprite(f))
            else: out.append(c)
        else: out.append(c)
    return out

def write_vswap(base_dir, out_dir, ext, frames, chunks=None, sn=None, ss=None):
    d = open(os.path.join(base_dir, f'VSWAP.{ext}'), 'rb').read()
    new = [FS.encode_sprite(f) for f in frames]
    chunks = chunks[:sn] + new + chunks[sn:]
    n2, sn2 = len(chunks), sn + len(new)
    pos = 6 + n2 * 6; pos = (pos + 3) & ~3
    o2 = []; body = bytearray()
    for c in chunks:
        if not c: o2.append(0); continue
        o2.append(pos + len(body)); body += c
        while len(body) % 4: body += b'\0'
    blob = struct.pack('<HHH', n2, ss, sn2) + struct.pack('<%dI' % n2, *o2) + struct.pack('<%dH' % n2, *[len(c) for c in chunks])
    blob += b'\0' * (pos - len(blob)) + bytes(body)
    open(os.path.join(out_dir, f'VSWAP.{ext}'), 'wb').write(blob)

def main():
    base = sys.argv[1]
    out_dir = sys.argv[2] if len(sys.argv) > 2 else os.path.join(HERE, '..', 'mods', 'fotr')
    FS.load_palette(os.path.join(HERE, '..', 'src', 'gamepal.bin'))
    ext = next(e for e in ('WL1', 'WL6', 'wl1', 'wl6') if os.path.exists(os.path.join(base, f'VSWAP.{e}')))
    d = open(os.path.join(base, f'VSWAP.{ext}'), 'rb').read()
    n, ss, sn = struct.unpack('<HHH', d[:6])
    offs = struct.unpack('<%dI' % n, d[6:6 + 4 * n]); lens = struct.unpack('<%dH' % n, d[6 + 4 * n:6 + 6 * n])
    chunks = [d[o:o + l] if o and l else b'' for o, l in zip(offs, lens)]
    base_pal6 = open(os.path.join(HERE, '..', 'src', 'gamepal.bin'), 'rb').read()
    pal6, ramp, navy = new_palette(base_pal6)
    base8 = FS.BASE.copy()
    chunks = remap_replaced(chunks, ss, sn, base8, set(FREE[:len(FELDGRAU) + len(NAVY)]))
    os.makedirs(out_dir, exist_ok=True)
    open(os.path.join(out_dir, 'GAMEPAL.BIN'), 'wb').write(pal6)
    FS.PAL = (np.frombuffer(pal6, dtype=np.uint8).reshape(256, 3).astype(int) << 2) | (np.frombuffer(pal6, dtype=np.uint8).reshape(256, 3).astype(int) >> 4)
    frames = FS.make_frames_recolor(chunks, ss, ramp, navy)
    L = build_level()
    if os.environ.get('FOTR_TEST_START'):      # test hook: x,y,tile(19 N,20 E,21 S,22 W)
        sx, sy, st = (int(v) for v in os.environ['FOTR_TEST_START'].split(','))
        L.p1[L.p1 == 19] = 0; L.obj(sx, sy, st)
    p0, area = finish(L)
    missing, ok, have = reach_check(L, p0)
    print(ascii_dump(L, p0)[:0], end='')
    rows = ascii_dump(L, p0).split('\n')
    y0 = min(i for i, r in enumerate(rows) if '.' in r or '@' in r) - 1
    y1 = max(i for i, r in enumerate(rows) if '.' in r or '@' in r) + 2
    print('\n'.join(rows[y0:y1]))
    print('areas:', int(area.max()) + 1, '| keys reachable:', sorted(have), '| exit reachable:', ok, '| unreachable objects:', missing)
    if missing or not ok: raise SystemExit('level validation failed')
    write_maps(base, out_dir, p0, L.p1, 'Breakout')
    write_vswap(base, out_dir, ext, frames, chunks, sn, ss)
    print('wrote', os.path.abspath(out_dir))

if __name__ == '__main__': main()
