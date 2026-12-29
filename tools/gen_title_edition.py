#!/usr/bin/env python3
"""Clean-room 3D SOLARA-RUST EDITION OBJ generator (greedy-merged quads + vanilla stone preview)."""
import math
from pathlib import Path
from PIL import Image, ImageDraw

# Crisp bold 5-row Minecraft slab glyphs; R/A/N/D/O/S/E/T/I/U/L clearly differentiated even at 128x16.
GLYPHS = {
    'S': [
        "01111",
        "10000",
        "01110",
        "00001",
        "11110",
    ],
    'O': [
        "01110",
        "10001",
        "10001",
        "10001",
        "01110",
    ],
    'L': [
        "1000",
        "1000",
        "1000",
        "1000",
        "1111",
    ],
    'A': [
        "01110",
        "10001",
        "11111",
        "10001",
        "10001",
    ],
    'R': [
        "11110",
        "10001",
        "11110",
        "10010",
        "10001",
    ],
    '-': [
        "000",
        "000",
        "111",
        "000",
        "000",
    ],
    'U': [
        "10001",
        "10001",
        "10001",
        "10001",
        "01110",
    ],
    'T': [
        "11111",
        "00100",
        "00100",
        "00100",
        "00100",
    ],
    ' ': [
        "000",
        "000",
        "000",
        "000",
        "000",
    ],
    'E': [
        "1111",
        "1000",
        "1110",
        "1000",
        "1111",
    ],
    'D': [
        "1110",
        "1001",
        "1001",
        "1001",
        "1110",
    ],
    'I': [
        "111",
        "010",
        "010",
        "010",
        "111",
    ],
    'N': [
        "10001",
        "11001",
        "10101",
        "10011",
        "10001",
    ],
}

TEXT = "SOLARA-RUST EDITION"
VP_X = 262.0
BASE_Y = 42.0
FOCAL = 901.06
PITCH_DEG = 31.21
WORLD_H = 38.0
WORLD_D = 14.0

PALETTE = {
    'highlight': (222, 222, 222, 255),
    'face':      (184, 184, 184, 255),
    'rim':       (138, 138, 138, 255),
    'extrusion': (70, 70, 70, 255),
    'edge':      (44, 44, 44, 255),
    'outline':   (12, 12, 12, 255),
}

def build_obj(text=TEXT, width_px=496.0, world_h=WORLD_H, world_d=WORLD_D):
    rows = 5
    gap = 1.0
    total_units = 0.0
    layout = []
    for idx, ch in enumerate(text):
        g = GLYPHS[ch]
        w = len(g[0])
        layout.append((ch, g, total_units, w))
        total_units += w
        if idx < len(text) - 1:
            if ch == ' ' or text[idx+1] == ' ':
                total_units += 0.6
            elif ch == '-' or text[idx+1] == '-':
                total_units += 0.7
            else:
                total_units += gap
    scale_x = width_px / total_units
    start_x = (512.0 - width_px) / 2.0
    sy = world_h / rows
    bevel = min(scale_x, sy) * 0.24
    z_front = 0.0
    z_bevel = 0.08
    z_back = -world_d

    verts = []
    vmap = {}
    def add_v(x, y, z):
        key = (round(x, 4), round(y, 4), round(z, 4))
        if key not in vmap:
            vmap[key] = len(verts) + 1
            verts.append(key)
        return vmap[key]

    def emit_quad(mtl, p0, p1, p2, p3, out_faces):
        out_faces.append((mtl, (add_v(*p0), add_v(*p1), add_v(*p2), add_v(*p3))))

    objects = []
    for ci, (ch, g, ux, gw) in enumerate(layout):
        if ch == ' ':
            continue
        faces = []
        solid = {(c, r) for r in range(rows) for c in range(gw) if g[r][c] == '1'}
        # Greedy-merge horizontal runs per row for fewer quads and zero internal cracks
        for r in range(rows):
            c = 0
            while c < gw:
                if (c, r) not in solid:
                    c += 1
                    continue
                c0 = c
                while c < gw and (c, r) in solid:
                    c += 1
                x0 = start_x + (ux + c0) * scale_x - VP_X
                x1 = start_x + (ux + c) * scale_x - VP_X
                y1 = (rows - r) * sy
                y0 = y1 - sy
                # Front face (+Z)
                emit_quad('face', (x0, y0, z_front), (x1, y0, z_front), (x1, y1, z_front), (x0, y1, z_front), faces)
                # Left/right outer edges of this merged horizontal run
                emit_quad('rim', (x0, y0, z_bevel), (x0 + bevel * 0.65, y0, z_bevel),
                          (x0 + bevel * 0.65, y1, z_bevel), (x0, y1, z_bevel), faces)
                emit_quad('edge', (x0, y0, z_back), (x0, y0, z_front), (x0, y1, z_front), (x0, y1, z_back), faces)
                emit_quad('rim', (x1 - bevel * 0.65, y0, z_bevel), (x1, y0, z_bevel),
                          (x1, y1, z_bevel), (x1 - bevel * 0.65, y1, z_bevel), faces)
                emit_quad('edge', (x1, y0, z_front), (x1, y0, z_back), (x1, y1, z_back), (x1, y1, z_front), faces)
                # Per-column exposed top/bottom runs
                for cc in range(c0, c):
                    cx0 = start_x + (ux + cc) * scale_x - VP_X
                    cx1 = start_x + (ux + cc + 1) * scale_x - VP_X
                    if (cc, r - 1) not in solid:
                        emit_quad('highlight', (cx0, y1 - bevel, z_bevel), (cx1, y1 - bevel, z_bevel),
                                  (cx1, y1, z_bevel), (cx0, y1, z_bevel), faces)
                        emit_quad('extrusion', (cx0, y1, z_front), (cx1, y1, z_front), (cx1, y1, z_back), (cx0, y1, z_back), faces)
                    if (cc, r + 1) not in solid:
                        emit_quad('rim', (cx0, y0, z_bevel), (cx1, y0, z_bevel),
                                  (cx1, y0 + bevel, z_bevel), (cx0, y0 + bevel, z_bevel), faces)
                        emit_quad('extrusion', (cx0, y0, z_back), (cx1, y0, z_back), (cx1, y0, z_front), (cx0, y0, z_front), faces)
                        emit_quad('edge', (cx0, y0, z_back), (cx1, y0, z_back), (cx1, y0, z_back + 2.0), (cx0, y0, z_back + 2.0), faces)
        objects.append((f"{ch}_{ci}", faces))

    lines = [
        "# Clean-room 3D SOLARA-RUST EDITION geometry (LGPL-3.0-or-later, Solara-Inc-Development)",
        f"# World units relative to VP_X={VP_X}, baseline y={BASE_Y}, Z=0 front.",
    ]
    for vx, vy, vz in verts:
        lines.append(f"v {vx:.4f} {vy:.4f} {vz:.4f}")
    for name, faces in objects:
        lines.append(f"o {name}")
        cur_mtl = None
        for mtl, (i0, i1, i2, i3) in faces:
            if mtl != cur_mtl:
                lines.append(f"usemtl {mtl}")
                cur_mtl = mtl
            lines.append(f"f {i0} {i1} {i2} {i3}")
    return "\n".join(lines) + "\n", verts, objects

def render_preview(verts, objects, out_path):
    W, H, SS = 512, 64, 2
    sw, sh = W * SS, H * SS
    pitch = math.radians(PITCH_DEG)
    cp, sp = math.cos(pitch), math.sin(pitch)
    def proj(v):
        x, y, z = v
        yr = y * cp + z * sp
        zr = -y * sp + z * cp
        depth = FOCAL - zr
        return ((VP_X + x * FOCAL / depth) * SS, (BASE_Y + 6.0 - yr * FOCAL / depth) * SS, depth)
    polys = []
    for _, faces in objects:
        for mtl, idxs in faces:
            pts = [proj(verts[i - 1]) for i in idxs]
            polys.append((sum(p[2] for p in pts) / 4.0, mtl, [(p[0], p[1]) for p in pts]))
    polys.sort(key=lambda t: -t[0])
    base = Image.new("RGBA", (sw, sh), (0, 0, 0, 0))
    draw = ImageDraw.Draw(base)
    for _, mtl, pts in polys:
        draw.polygon(pts, fill=PALETTE[mtl])
    out = Image.new("RGBA", (sw, sh), (0, 0, 0, 0))
    mpx, opx = base.load(), out.load()
    R = 3 * SS
    for y in range(sh):
        for x in range(sw):
            if mpx[x, y][3] > 0: continue
            hit = False
            for dy in range(-R, R + 1, 2):
                ny = y + dy
                if 0 <= ny < sh:
                    for dx in range(-R, R + 1, 2):
                        nx = x + dx
                        if 0 <= nx < sw and mpx[nx, ny][3] > 0:
                            hit = True; break
                if hit: break
            if hit: opx[x, y] = PALETTE['outline']
    out.alpha_composite(base)
    img = out.resize((W, H), Image.Resampling.LANCZOS)
    sheet = Image.new("RGBA", (1040, 260), (24, 30, 44, 255))
    big = img.resize((1024, 128), Image.NEAREST)
    sheet.paste(big, (8, 12), big)
    mid = img.resize((256, 32), Image.NEAREST)
    sheet.paste(mid, (392, 165), mid)
    sml = img.resize((128, 16), Image.NEAREST)
    sheet.paste(sml, (456, 220), sml)
    sheet.save(out_path)

if __name__ == "__main__":
    obj_text, verts, objects = build_obj()
    Path("/root/.gemini/antigravity/brain/89269ba4-6c2c-410d-a07d-37fd2b5ecdf3/scratch/solara_rust_edition.obj").write_text(obj_text)
    render_preview(verts, objects, "/root/.gemini/antigravity/brain/89269ba4-6c2c-410d-a07d-37fd2b5ecdf3/scratch/edition_preview_v2.png")
    print(f"verts={len(verts)} objs={len(objects)} lines={len(obj_text.splitlines())}")
