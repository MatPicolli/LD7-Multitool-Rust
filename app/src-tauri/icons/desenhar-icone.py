# Ícone do LD7 Multitool: quadrado arredondado com o degradê da marca do Relevo e "LD7" em Montserrat.
# Uso: python desenhar-icone.py node_modules/@fontsource/montserrat/files/montserrat-latin-700-normal.woff icone.png
#      npx tauri icon icone.png   (gera todos os tamanhos em src-tauri/icons)
import sys
from PIL import Image, ImageDraw, ImageFilter, ImageFont, ImageChops

FONTE, SAIDA = sys.argv[1], sys.argv[2]
N = 4096  # desenha 4x maior e reduz, para bordas lisas
m, r = int(N * 0.0625), int(N * 0.205)
forma = Image.new("L", (N, N), 0)
ImageDraw.Draw(forma).rounded_rectangle([m, m, N - m, N - m], radius=r, fill=255)

# Degradê diagonal --brand-start (#ffa031) → --brand-end (#f2404c)
a, b = (0xFF, 0xA0, 0x31), (0xF2, 0x40, 0x4C)
v = Image.linear_gradient("L")
grad = Image.blend(v, v.rotate(90), 0.5).resize((N, N), Image.BICUBIC)
fundo = Image.composite(Image.new("RGB", (N, N), b), Image.new("RGB", (N, N), a), grad)

# Luz por cima (relevo): branco suave no alto, sumindo no meio
luz = Image.linear_gradient("L").resize((N, N)).point(lambda v: int(max(0, 255 - v * 2) * 0.22))
fundo = Image.composite(Image.new("RGB", (N, N), (255, 255, 255)), fundo, luz)
icone = Image.new("RGBA", (N, N), (0, 0, 0, 0))
icone.paste(fundo, (0, 0), forma)

# Texto com sombra leve embaixo
fonte = ImageFont.truetype(FONTE, int(N * 0.34))
t = "LD7"
x0, y0, x1, y1 = ImageDraw.Draw(icone).textbbox((0, 0), t, font=fonte)
pos = ((N - (x1 - x0)) // 2 - x0, (N - (y1 - y0)) // 2 - y0)
sombra = Image.new("L", (N, N), 0)
ImageDraw.Draw(sombra).text((pos[0], pos[1] + int(N * 0.012)), t, font=fonte, fill=90)
sombra = ImageChops.multiply(sombra.filter(ImageFilter.GaussianBlur(N * 0.012)), forma)
icone = Image.alpha_composite(icone, Image.merge("RGBA", (*[Image.new("L", (N, N), 120)] * 3, sombra)).convert("RGBA").point(lambda v: v) )
ImageDraw.Draw(icone).text(pos, t, font=fonte, fill=(255, 255, 255, 255))
icone.resize((1024, 1024), Image.LANCZOS).save(SAIDA)
