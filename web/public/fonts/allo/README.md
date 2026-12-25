# Allo, as this site serves it

Two cuts of `AlloVariable.woff2` (Silicon Accounts keeps the whole font at `web/assets/fonts/allo/`): the letters and
symbols the interface uses, and the rest of the Latin letters. Both keep the weights 400 to 700 and every optical size,
at roundness 20. `OFL.txt` ships with them. Use a new file name when the font changes: the files are cached for a year.

With FontTools and Brotli installed, `python cut.py AlloVariable.woff2 <folder>` makes them again:

```python
import sys
from fontTools import subset
from fontTools.ttLib import TTFont
from fontTools.varLib.instancer import instantiateVariableFont
src, out = sys.argv[1:3]
latin = [*range(0x20, 0x7F), *range(0xA0, 0x100), 0x152, 0x153, *range(0x2000, 0x2070), 0x20AC, 0x2122, *range(0x2190, 0x2200), *range(0x2200, 0x2400), *range(0x25A0, 0x2600)]
ext = [*range(0x100, 0x152), *range(0x154, 0x180), 0x192, 0x1A0, 0x1A1, 0x1AF, 0x1B0, *range(0x218, 0x21C), 0x2BC, 0x2DD, *range(0x300, 0x330), *range(0x1E00, 0x1F00), *range(0x20A0, 0x20AC), *range(0x20AD, 0x20C1), 0x2103, 0x2109, 0x2116]
for name, chars in {"allo-latin-v1": latin, "allo-latin-ext-v1": ext}.items():
    font = TTFont(src)
    options = subset.Options()
    options.hinting = False
    options.layout_features = ["kern", "liga", "calt", "ccmp", "locl", "mark", "mkmk", "tnum", "case", "zero"]
    cut = subset.Subsetter(options)
    cut.populate(unicodes=chars)
    cut.subset(font)
    font = instantiateVariableFont(font, {"ROND": 20, "wght": (400, 700)})
    font.flavor = "woff2"
    font.save(f"{out}/{name}.woff2")
```
