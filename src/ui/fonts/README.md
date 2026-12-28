# 画面の書体（D-251）

Google Fonts の Noto Sans JP の可変の file から、太さ 500 と 700 を 1 つずつ取り出したもの。字は 1 つも減らしていない（17,936 の字形）。ライセンスは [OFL.txt](OFL.txt)。

| file                    | sha256                                                             |
| ----------------------- | ------------------------------------------------------------------ |
| 元 `NotoSansJP-wght.ttf` | `c2f3b4d463500a2ddcd3849cded1fceeb9fd6d1c32e6cbecd568453ba50fc68f` |
| `NotoSansJP-Medium.woff` | `f9c2f4cd297f2bc730e98b322865aa79c346df7bc2d029563a0bfe0d35b8f02e` |
| `NotoSansJP-Bold.woff`   | `2043315bc3104f11d9c95e8f7833cca17e68395ab6c4bbabb17cf038463de1bf` |

作り方（fonttools 4.60.1。形は、Python の標準の zlib だけで作れる woff）:

```python
from fontTools.ttLib import TTFont
from fontTools.varLib.instancer import instantiateVariableFont

for weight, name in ((500, "Medium"), (700, "Bold")):
    font = TTFont("NotoSansJP-wght.ttf", recalcTimestamp=False)
    instantiateVariableFont(font, {"wght": weight}, inplace=True, updateFontNames=True)
    font.flavor = "woff"
    font.save(f"NotoSansJP-{name}.woff")
```
