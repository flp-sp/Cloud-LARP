"""Gera os ícones do Cloud LARP a partir da paleta definida em assets/branding.md."""

from pathlib import Path
from PIL import Image, ImageDraw

ROOT = Path(__file__).resolve().parent.parent / "src-tauri" / "icons"
ROOT.mkdir(parents=True, exist_ok=True)

FOREST = (13, 92, 52)
EMERALD = (27, 142, 74)
LIME = (140, 198, 63)
BLACK = (0, 0, 0)


def draw_cloud(draw: ImageDraw.ImageDraw, cx: int, cy: int, scale: float, color):
    """Desenha nuvem estilizada com cadeado embutido."""
    s = scale
    # Corpo da nuvem (círculos + base)
    circles = [
        (cx - 0.30 * s, cy + 0.06 * s, 0.28 * s),
        (cx - 0.02 * s, cy - 0.14 * s, 0.36 * s),
        (cx + 0.32 * s, cy + 0.04 * s, 0.28 * s),
    ]
    for x, y, r in circles:
        draw.ellipse((x - r, y - r, x + r, y + r), fill=color)
    draw.rounded_rectangle(
        (cx - 0.55 * s, cy + 0.02 * s, cx + 0.58 * s, cy + 0.34 * s),
        radius=int(0.16 * s),
        fill=color,
    )
    # Cadeado em preto (contraste sobre a nuvem)
    lock_color = BLACK
    lw = max(2, int(0.045 * s))
    draw.arc(
        (cx - 0.13 * s, cy - 0.17 * s, cx + 0.13 * s, cy + 0.09 * s),
        start=180,
        end=360,
        fill=lock_color,
        width=lw,
    )
    draw.rounded_rectangle(
        (cx - 0.16 * s, cy - 0.02 * s, cx + 0.16 * s, cy + 0.23 * s),
        radius=int(0.04 * s),
        fill=lock_color,
    )
    draw.ellipse(
        (cx - 0.025 * s, cy + 0.06 * s, cx + 0.025 * s, cy + 0.11 * s),
        fill=LIME,
    )


def make_icon(size: int, bg, cloud_color) -> Image.Image:
    img = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)
    d.rounded_rectangle(
        (0, 0, size - 1, size - 1),
        radius=int(size * 0.22),
        fill=bg,
    )
    draw_cloud(d, size / 2, size / 2, size * 0.72, cloud_color)
    return img


def main():
    main_icon = make_icon(512, FOREST, LIME)
    main_icon.save(ROOT / "icon.png")
    main_icon.save(ROOT / "icon.ico", sizes=[(16, 16), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)])

    tray_colors = {
        "offline": ((18, 28, 22), (110, 130, 116)),
        "connecting": ((35, 28, 10), (229, 176, 76)),
        "online": (FOREST, LIME),
        "error": ((44, 18, 20), (224, 92, 92)),
    }
    for name, (bg, fg) in tray_colors.items():
        make_icon(64, bg, fg).save(ROOT / f"tray-{name}.png")

    print(f"Ícones gerados em {ROOT}")


if __name__ == "__main__":
    main()
