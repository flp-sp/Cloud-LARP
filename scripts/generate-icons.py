"""Gera os ícones do Cloud LARP a partir de assets/logo.png e da paleta de branding."""

from pathlib import Path
from PIL import Image, ImageDraw

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / "src-tauri" / "icons"
OUT.mkdir(parents=True, exist_ok=True)
LOGO_PATH = ROOT / "assets" / "logo.png"

FOREST = (13, 92, 52)
EMERALD = (27, 142, 74)
LIME = (140, 198, 63)
BLACK = (0, 0, 0)


def logo_content() -> Image.Image:
    """Recorta o conteúdo visível da logo oficial, preservando a transparência."""
    img = Image.open(LOGO_PATH).convert("RGBA")
    bbox = img.getchannel("A").getbbox()
    return img.crop(bbox) if bbox else img


def fit_logo(size: int, logo: Image.Image, max_width: float = 0.82, max_height: float = 0.55) -> Image.Image:
    ratio = min(size * max_width / logo.width, size * max_height / logo.height)
    w, h = max(1, int(logo.width * ratio)), max(1, int(logo.height * ratio))
    return logo.resize((w, h), Image.Resampling.LANCZOS)


def tinted(logo: Image.Image, color) -> Image.Image:
    """Aplica uma cor uniforme mantendo o canal alpha da logo."""
    out = Image.new("RGBA", logo.size, (*color, 0))
    out.putalpha(logo.getchannel("A"))
    out.paste((*color, 255), (0, 0), logo.getchannel("A"))
    return out


def compose(size: int, bg, logo: Image.Image) -> Image.Image:
    img = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)
    d.rounded_rectangle((0, 0, size - 1, size - 1), radius=int(size * 0.22), fill=bg)
    scaled = fit_logo(size, logo)
    pos = ((size - scaled.width) // 2, (size - scaled.height) // 2)
    img.alpha_composite(scaled, pos)
    return img


def main():
    logo = logo_content()
    # Ícone principal: logo original sobre fundo escuro com moldura verde
    main_icon = compose(512, (7, 16, 12, 255), logo)
    draw = ImageDraw.Draw(main_icon)
    draw.rounded_rectangle(
        (6, 6, 505, 505), radius=int(512 * 0.20), outline=(*EMERALD, 180), width=6
    )
    main_icon.save(OUT / "icon.png")
    main_icon.save(
        OUT / "icon.ico",
        sizes=[(16, 16), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)],
    )

    tray_colors = {
        "offline": ((18, 28, 22, 255), (122, 142, 128)),
        "connecting": ((35, 28, 10, 255), (229, 176, 76)),
        "online": ((*FOREST, 255), LIME),
        "error": ((44, 18, 20, 255), (224, 92, 92)),
    }
    for name, (bg, fg) in tray_colors.items():
        compose(64, bg, tinted(logo, fg)).save(OUT / f"tray-{name}.png")

    # Versão otimizada da logo para o cliente (mantém assets/logo.png como fonte original)
    ui_logo = logo.resize((640, round(640 * logo.height / logo.width)), Image.Resampling.LANCZOS)
    ui_logo.save(ROOT / "ui" / "logo.png", optimize=True)

    print(f"Ícones gerados em {OUT} e ui/logo.png a partir de {LOGO_PATH.name}")


if __name__ == "__main__":
    main()
