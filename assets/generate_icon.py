#!/usr/bin/env python3
"""Generate the AdiLive icon: a bold gradient "A" on a dark studio tile.

Outputs (next to this script):
    icon.png          1024x1024 master
    logo-mark.png     512x512 (README / repo social preview source)
    icons/icon-<n>.png  16, 24, 32, 48, 64, 128, 256, 512
    icon.ico          multi-resolution Windows icon (16..256)

The mark is drawn geometrically (no font dependency) at 4x and downscaled,
so every size stays crisp and the "A" remains readable at 16px.
Requires Pillow:  pip install Pillow
"""

from pathlib import Path

from PIL import Image, ImageDraw, ImageFilter

HERE = Path(__file__).resolve().parent
SS = 4  # supersampling factor
SIZE = 1024

# Studio gradient: violet -> magenta -> cyan (diagonal).
GRADIENT_STOPS = [
    (0.00, (124, 58, 237)),   # violet
    (0.52, (236, 72, 153)),   # magenta/pink
    (1.00, (6, 182, 212)),    # cyan
]
TILE_TOP = (23, 27, 43)       # deep navy
TILE_BOTTOM = (10, 12, 22)    # near-black navy
LIVE_DOT = (254, 44, 85)      # live red-pink


def _lerp(a, b, t):
    return tuple(round(a[i] + (b[i] - a[i]) * t) for i in range(3))


def _gradient(size):
    """Diagonal multi-stop gradient as an RGB image."""
    small = 256
    img = Image.new("RGB", (small, small))
    px = img.load()
    for y in range(small):
        for x in range(small):
            t = (x + y) / (2 * (small - 1))
            for (t0, c0), (t1, c1) in zip(GRADIENT_STOPS, GRADIENT_STOPS[1:]):
                if t0 <= t <= t1:
                    px[x, y] = _lerp(c0, c1, (t - t0) / (t1 - t0))
                    break
            else:
                px[x, y] = GRADIENT_STOPS[-1][1]
    return img.resize((size, size), Image.BICUBIC)


def _vertical_gradient(size, top, bottom):
    img = Image.new("RGB", (1, size))
    for y in range(size):
        img.putpixel((0, y), _lerp(top, bottom, y / (size - 1)))
    return img.resize((size, size))


def draw_master():
    s = SIZE * SS
    img = Image.new("RGBA", (s, s), (0, 0, 0, 0))

    # --- dark rounded studio tile -------------------------------------
    margin = int(s * 0.045)
    radius = int(s * 0.225)
    tile_mask = Image.new("L", (s, s), 0)
    ImageDraw.Draw(tile_mask).rounded_rectangle(
        [margin, margin, s - margin, s - margin], radius, fill=255
    )
    tile = _vertical_gradient(s, TILE_TOP, TILE_BOTTOM).convert("RGBA")
    img.paste(tile, (0, 0), tile_mask)

    # Soft gradient glow behind the A (studio light feel).
    glow = Image.new("RGBA", (s, s), (0, 0, 0, 0))
    gd = ImageDraw.Draw(glow)
    gd.ellipse([s * 0.18, s * 0.10, s * 0.82, s * 0.78],
               fill=(168, 85, 247, 90))
    glow = glow.filter(ImageFilter.GaussianBlur(s * 0.06))
    glow.putalpha(Image.composite(glow.getchannel("A"),
                                  Image.new("L", (s, s), 0), tile_mask))
    img.alpha_composite(glow)

    # Hairline inner border so the tile reads on dark taskbars too.
    border = Image.new("RGBA", (s, s), (0, 0, 0, 0))
    ImageDraw.Draw(border).rounded_rectangle(
        [margin, margin, s - margin, s - margin], radius,
        outline=(255, 255, 255, 46), width=max(2, s // 256),
    )
    img.alpha_composite(border)

    # --- geometric "A" as a mask, filled with the gradient ------------
    a_mask = Image.new("L", (s, s), 0)
    d = ImageDraw.Draw(a_mask)
    apex = (s * 0.500, s * 0.205)
    left_foot = (s * 0.235, s * 0.795)
    right_foot = (s * 0.765, s * 0.795)
    stroke = int(s * 0.128)
    d.line([left_foot, apex, right_foot], fill=255, width=stroke, joint="curve")
    for cx, cy in (left_foot, right_foot, apex):  # round caps / apex
        r = stroke / 2
        d.ellipse([cx - r, cy - r, cx + r, cy + r], fill=255)
    # Crossbar: a broadcast bar with rounded ends, slightly above centre.
    bar_y = s * 0.625
    bar_half = s * 0.148
    bar_w = int(s * 0.082)
    d.line([(s * 0.5 - bar_half, bar_y), (s * 0.5 + bar_half, bar_y)],
           fill=255, width=bar_w)
    for cx in (s * 0.5 - bar_half, s * 0.5 + bar_half):
        r = bar_w / 2
        d.ellipse([cx - r, bar_y - r, cx + r, bar_y + r], fill=255)

    # Drop shadow for the A, then the gradient A itself.
    shadow = Image.new("RGBA", (s, s), (0, 0, 0, 0))
    shadow.paste((0, 0, 0, 150), (0, int(s * 0.012)), a_mask)
    shadow = shadow.filter(ImageFilter.GaussianBlur(s * 0.012))
    shadow.putalpha(Image.composite(shadow.getchannel("A"),
                                    Image.new("L", (s, s), 0), tile_mask))
    img.alpha_composite(shadow)
    img.paste(_gradient(s).convert("RGBA"), (0, 0), a_mask)

    # --- live dot, top-right, with a white ring ------------------------
    dot_c = (s * 0.782, s * 0.218)
    dot_r = s * 0.052
    ring_r = dot_r * 1.45
    d = ImageDraw.Draw(img)
    d.ellipse([dot_c[0] - ring_r, dot_c[1] - ring_r,
               dot_c[0] + ring_r, dot_c[1] + ring_r], fill=(255, 255, 255, 255))
    d.ellipse([dot_c[0] - dot_r, dot_c[1] - dot_r,
               dot_c[0] + dot_r, dot_c[1] + dot_r], fill=LIVE_DOT + (255,))

    return img.resize((SIZE, SIZE), Image.LANCZOS)


def main():
    master = draw_master()
    master.save(HERE / "icon.png")
    master.resize((512, 512), Image.LANCZOS).save(HERE / "logo-mark.png")
    icons_dir = HERE / "icons"
    icons_dir.mkdir(exist_ok=True)
    sizes = [16, 24, 32, 48, 64, 128, 256, 512]
    for n in sizes:
        master.resize((n, n), Image.LANCZOS).save(icons_dir / f"icon-{n}.png")
    master.save(
        HERE / "icon.ico",
        format="ICO",
        sizes=[(n, n) for n in (16, 24, 32, 48, 64, 128, 256)],
    )
    print("AdiLive icon written: icon.png, logo-mark.png, icons/, icon.ico")


if __name__ == "__main__":
    main()
