#!/usr/bin/env python3
"""Build the Fall of the Reich map-only preview from legally obtained Wolf3D data.

python3 tools/fotr_build.py --validate
python3 tools/fotr_build.py <base_data_dir> [out_dir]

No VSWAP, palette, enemy or audio changes. Requires numpy.
"""
import os, sys, struct
import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))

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
    L.obj(32, 47, 108 + 0)                                  # first guard, standing, facing east
    # closet treasure
    for (x, y, v) in [(43, 47, 52), (44, 47, 53), (43, 49, 54), (44, 49, 55), (45, 48, 56)]: L.obj(x, y, v)
    # hall: columns, lamps, patrols
    for (x, y) in [(30, 35), (30, 39), (40, 35), (40, 39), (35, 37)]: L.obj(x, y, 30)
    L.obj(26, 36, 27); L.obj(44, 36, 27); L.obj(35, 34, 27)
    L.obj(25, 38, 48); L.obj(45, 40, 49)
    L.obj(25, 33, 90); L.obj(45, 33, 96); L.obj(45, 41, 94); L.obj(25, 41, 92)   # patrol corners (clockwise)
    L.obj(34, 33, 112 + 0)                                  # guard patrol, east
    L.obj(36, 41, 112 + 2)                                  # guard patrol, west
    L.obj(30, 33, 148)                              # (medium+) guard patrol east
    # library
    for (x, y) in [(31, 25), (31, 29), (39, 29)]: L.obj(x, y, 25)
    L.obj(35, 26, 27); L.obj(40, 25, 44)                    # silver key
    L.obj(33, 28, 108 + 3)                                  # guard, facing south
    L.obj(38, 27, 108 + 2)                                  # guard, facing west
    L.obj(36, 25, 116 + 3)                                  # officer
    L.obj(30, 29, 48)
    # library alcove (east of the library) with a one-way shortcut feel: ammo and a cross
    L.obj(44, 27, 52); L.obj(45, 27, 49)
    # armory
    L.obj(54, 36, 50)                                       # machine gun
    for (x, y) in [(50, 33), (50, 40), (55, 40)]: L.obj(x, y, 49)
    L.obj(55, 33, 43)                                       # gold key
    for (x, y) in [(52, 34), (52, 39)]: L.obj(x, y, 58)  # barrels
    L.obj(53, 37, 108 + 2); L.obj(51, 36, 108 + 0); L.obj(49, 33, 108 + 3 + 36)
    L.obj(56, 41, 134)                              # dog (stand)
    # exit hall
    L.obj(14, 35, 26); L.obj(14, 39, 26); L.obj(20, 35, 31); L.obj(20, 39, 31)
    L.obj(17, 37, 108 + 0); L.obj(19, 36, 108 + 3); L.obj(19, 38, 108 + 1)
    L.obj(13, 40, 48); L.obj(22, 34, 49)
    return L

def build_lockdown():
    """E1M2: detention administration and security offices."""
    L = Lvl()
    rooms = [
        (7,47,14,54,8,9), (16,48,39,51,8,9),
        (18,42,24,46,8,9), (27,42,33,46,8,9),
        (18,53,24,58,17,17), (27,53,35,58,17,17),
        (41,45,50,54,1,2), (42,31,49,43,1,2),
        (36,21,51,29,12,12), (28,33,40,40,17,17),
        (18,33,26,40,2,1), (51,33,59,40,1,2),
    ]
    for x0,y0,x1,y1,a,b in rooms: L.room(x0,y0,x1,y1,a,b)
    for x0,y0,x1,y1,a,b in rooms: L.ring(x0,y0,x1,y1,a,b)
    for x,y,v,lock in [
        (15,50,True,0), (21,47,False,0), (30,47,False,0),
        (21,52,False,0), (31,52,False,0), (40,50,True,0),
        (45,44,False,0), (45,30,False,0),
        (41,36,True,2), (27,36,True,0), (50,36,True,1),
    ]: L.door(x,y,v,lock)
    L.wall(60,36,21)
    # Original object and actor tiles only. Keep entry and door approaches clear.
    for x,y,t in [
        (9,50,20), (8,48,47), (12,53,49),
        (26,49,108), (37,49,108+2+36),
        (20,43,108+3), (23,45,47), (29,43,134),
        (32,45,49), (20,55,108+1), (23,57,48),
        (29,55,108+1+36), (34,57,49), (30,57,52),
        (43,47,108+2), (48,52,108+2), (48,46,126+3+72),
        (43,52,47), (49,53,49), (44,40,108+1),
        (47,33,108+3+36), (43,34,49),
        (39,24,116), (49,26,108+2), (48,23,44), (38,28,48),
        (30,35,126), (38,38,108+2), (31,39,50),
        (20,35,108), (24,38,43), (19,39,49), (25,34,53),
        (54,35,108+1), (57,38,126+2+36), (52,39,48),
    ]: L.obj(x,y,t)
    return L

def build_barracks():
    """E1M3: interconnected sleeping quarters, mess, store and command wing."""
    L = Lvl()
    # Arrival, main hall, three linked dormitories, northern offices,
    # southern quarters, hidden cache, and locked command wing.
    rooms = [
        (5, 44, 8, 51, 8, 9),
        (10, 46, 43, 49, 1, 2),
        (12, 36, 19, 44, 17, 17),
        (21, 36, 28, 44, 17, 17),
        (30, 36, 38, 44, 12, 12),
        (12, 25, 19, 34, 2, 1),
        (21, 25, 28, 34, 8, 9),
        (30, 25, 38, 34, 17, 17),
        (12, 51, 19, 58, 17, 17),
        (21, 51, 28, 58, 17, 17),
        (30, 51, 38, 58, 1, 2),
        (40, 36, 43, 42, 2, 1),
        (45, 43, 55, 51, 1, 2),
        (46, 32, 54, 41, 12, 12),
    ]
    for x0,y0,x1,y1,a,b in rooms: L.room(x0,y0,x1,y1,a,b)
    for x0,y0,x1,y1,a,b in rooms: L.ring(x0,y0,x1,y1,a,b)
    for x,y,v,lock in [
        (9, 47, True, 0),
        (15, 45, False, 0),
        (24, 45, False, 0),
        (34, 45, False, 0),
        (20, 40, True, 0),
        (29, 40, True, 0),
        (15, 35, False, 0),
        (24, 35, False, 0),
        (34, 35, False, 2),
        (15, 50, False, 0),
        (24, 50, False, 0),
        (34, 50, False, 0),
        (44, 47, True, 1),
        (50, 42, False, 0),
    ]: L.door(x,y,v,lock)
    L.wall(55,36,21)
    # Secret opens east; the first two tiles of travel are empty.
    L.wall(39,40,2)
    L.obj(39,40,98)
    for x,y,t in [
        (6, 47, 20),
        (7, 45, 47),
        (7, 50, 49),
        (12, 47, 108),
        (40, 48, 110),
        (28, 47, 180),
        (13, 37, 45),
        (18, 37, 45),
        (13, 43, 45),
        (18, 43, 45),
        (16, 39, 111),
        (17, 42, 44),
        (14, 42, 49),
        (22, 37, 45),
        (27, 37, 45),
        (22, 43, 45),
        (27, 43, 45),
        (25, 39, 111),
        (23, 41, 144),
        (26, 42, 47),
        (31, 37, 25),
        (37, 37, 25),
        (35, 39, 118),
        (32, 42, 108),
        (36, 43, 49),
        (13, 26, 47),
        (18, 27, 48),
        (15, 29, 111),
        (17, 32, 49),
        (22, 26, 52),
        (27, 27, 53),
        (25, 29, 134),
        (23, 32, 49),
        (31, 26, 25),
        (37, 26, 25),
        (34, 28, 129),
        (32, 31, 116),
        (36, 32, 43),
        (31, 33, 48),
        (13, 52, 45),
        (18, 52, 45),
        (15, 55, 109),
        (17, 57, 47),
        (22, 52, 45),
        (27, 52, 45),
        (25, 55, 145),
        (23, 57, 49),
        (31, 52, 58),
        (37, 52, 58),
        (34, 55, 109),
        (32, 57, 49),
        (36, 57, 50),
        (42, 37, 52),
        (42, 42, 53),
        (43, 39, 54),
        (43, 41, 48),
        (47, 44, 25),
        (53, 44, 25),
        (48, 48, 126),
        (53, 48, 146),
        (54, 50, 49),
        (47, 33, 25),
        (53, 33, 25),
        (49, 36, 117),
        (53, 38, 200),
        (47, 40, 48),
    ]: L.obj(x,y,t)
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
    if L.p1[48, 41] == 98:
        closet = area[48, 43]; guard = area[48, 40]
        area[area == closet] = guard
    if L.p1[40, 39] == 98:
        closet = area[40, 40]; hall = area[40, 38]
        area[area == closet] = hall
    out = L.p0.copy()
    for y in range(N):
        for x in range(N):
            if L.floor[y, x] and not (90 <= L.p0[y, x] <= 101): out[y, x] = 107 + area[y, x]
    # doors keep their door tile
    for y in range(N):
        for x in range(N):
            if L.floor[y, x] and 90 <= L.p0[y, x] <= 101: out[y, x] = L.p0[y, x]
    # All four edges remain solid. Normal elevator pads must not use secret area 107.
    assert (out[0] < 90).all() and (out[-1] < 90).all() and (out[:, 0] < 90).all() and (out[:, -1] < 90).all()
    for y, x in np.argwhere(out == 21):
        for dx in (-1, 1):
            if out[y, x + dx] == 107: out[out == 107] = 107 + n
    assert np.max(out) <= 143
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

def reach_check(L, out, blocked=()):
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
            if L.p1[y, x] == 43 and 'gold' not in have and 'gold' not in blocked: have.add('gold'); changed = True
            if L.p1[y, x] == 44 and 'silver' not in have and 'silver' not in blocked: have.add('silver'); changed = True
    # pushwall secrets: reachable if the wall's front cell is reachable
    for y in range(N):
        for x in range(N):
            if not blocked and L.p1[y, x] == 98:
                if not any((x + dx, y + dy) in seen for dx, dy in ((1, 0), (-1, 0), (0, 1), (0, -1))): raise SystemExit(f'pushwall at {(x,y)} unreachable')
    # push-wall interiors are reached only through the wall: add the closet cells
    missing = []
    for y in range(N):
        for x in range(N):
            o = L.p1[y, x]
            if (23 <= o < 98 or 108 <= o <= 259 or o == 124) and L.floor[y, x] and (x, y) not in seen: missing.append((x, y, int(o)))
    elev = [(x, y) for y in range(N) for x in range(N) if out[y, x] == 21]
    ok = any((x + dx, y) in seen for (x, y) in elev for dx in (-1, 1))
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

def write_maps(base_dir, out_dir, levels):
    ext = None
    for e in ('WL1', 'WL6', 'wl1', 'wl6'):
        if os.path.exists(os.path.join(base_dir, f'MAPHEAD.{e}')): ext = e; break
    assert ext, 'MAPHEAD not found'
    head = bytearray(open(os.path.join(base_dir, f'MAPHEAD.{ext}'), 'rb').read())
    data = bytearray(open(os.path.join(base_dir, f'GAMEMAPS.{ext}'), 'rb').read())
    tag = struct.unpack('<H', head[:2])[0]
    for index, (level_p0, level_p1, name) in enumerate(levels):
        planes = [plane_chunk(level_p0, tag), plane_chunk(level_p1, tag), plane_chunk(np.zeros((N, N), dtype=np.int32), tag)]
        pos = len(data) + 38
        starts = []
        for c in planes: starts.append(pos); pos += len(c)
        hdr = struct.pack('<3I3HHH', *starts, *[len(c) for c in planes], N, N) + name.encode().ljust(16, b'\0')[:16]
        assert len(hdr) == 38
        new_off = len(data)
        data += hdr + b''.join(planes)
        struct.pack_into('<I', head, 2 + 4 * index, new_off)
    os.makedirs(out_dir, exist_ok=True)
    open(os.path.join(out_dir, f'MAPHEAD.{ext}'), 'wb').write(head)
    open(os.path.join(out_dir, f'GAMEMAPS.{ext}'), 'wb').write(data)
    return ext


def main():
    levels = []
    for name, builder in [('Breakout', build_level), ('Lockdown', build_lockdown), ('The Barracks', build_barracks)]:
        L = builder()
        p0, area = finish(L)
        missing, ok, have = reach_check(L, p0)
        assert not np.any(L.p1 >= 270), 'custom actor tile'
        if missing or not ok or have != {'gold', 'silver'}:
            raise SystemExit(f'{name}: validation failed: {missing}, exit={ok}, keys={have}')
        for key in ('gold', 'silver'):
            _, bypass, _ = reach_check(L, p0, blocked=(key,))
            if bypass: raise SystemExit(f'{name}: exit bypasses {key} lock')
        print(f'{name}: {int(area.max())+1} areas, keys={sorted(have)}, exit reachable')
        levels.append((p0, L.p1, name))
    if len(sys.argv) == 2 and sys.argv[1] == '--validate': return
    if len(sys.argv) not in (2,3):
        raise SystemExit(__doc__)
    out = sys.argv[2] if len(sys.argv) == 3 else os.path.join(HERE, '..', 'mods', 'fotr')
    # Old generated custom assets must never silently override the original game.
    if os.path.isdir(out) and any(n.upper().startswith(('VSWAP.', 'GAMEPAL.')) for n in os.listdir(out)):
        raise SystemExit('Remove stale FOTR VSWAP/GAMEPAL files from the output directory first.')
    if os.path.realpath(sys.argv[1]) == os.path.realpath(out):
        raise SystemExit('Output directory must differ from original game data directory.')
    write_maps(sys.argv[1], out, levels)
    print('Wrote map-only preview to', os.path.abspath(out))

if __name__ == '__main__': main()
