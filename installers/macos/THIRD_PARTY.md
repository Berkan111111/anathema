# Third party

The app has no code dependencies. It bundles six font files (four families), all under the SIL Open Font License 1.1.
The licence texts sit next to the fonts in `Sources/AnathemaUI/Resources/Fonts/` and are copied into the app.

| Font | Used for | Licence text |
|---|---|---|
| Piazzolla (Regular and SemiBold, cut by `tools/fonts/make-piazzolla.py`) | everything people read | `OFL-piazzolla.txt` |
| Pixelify Sans (600) | window titles, the name, step numbers | `OFL-pixelify-sans.txt` |
| EB Garamond (variable, Latin file plus a Greek file, condensed to 80% at run time) | big headlines | `OFL-eb-garamond.txt` |
| Martian Mono (variable) | logs and paths | `OFL-martian-mono.txt` |

Piazzolla is made by `tools/fonts/make-piazzolla.py` from release 2.005 of github.com/huertatipografica/piazzolla (Copyright 2018 The Piazzolla Project Authors): one static file per weight, optical size 14, Latin, Greek and Cyrillic. The other fonts came from `anathema-web/public/fonts` as woff2 and were converted to TTF with fontTools (no other change). `fonts-from-site.sh` repeats that conversion and checks the source hashes.

SHA-256 of the bundled TTFs (also in `Sources/AnathemaUI/Resources/Fonts/FONTS.sha256`):

| File | SHA-256 |
|---|---|
| `EBGaramond-Greek.ttf` | `3c193e61d72d8a24e9139e59c55f5d86a534931505f005ff385de111bbb856c3` |
| `EBGaramond.ttf` | `2dbb8f5933bfd0608a7a6d3d7864194a198c05a7f248e77ad663a89ddb6c0899` |
| `MartianMono.ttf` | `9b64155ced08dfa7b171e44760215e82441871f479a3b9da037560f4576ae5df` |
| `Piazzolla-Regular.ttf` | `7e978033ea805d8e3f7eb56d77af232c1241cf536854802c6090abf5714e4109` |
| `Piazzolla-SemiBold.ttf` | `c13d50fd2f01743c1a6e34b717c7a3fa445b708155bdcfd4c7aab166ba7e970d` |
| `PixelifySans-600.ttf` | `262f228f5312d14431780193855f7cdede64ad5244bf13ddf85177b7471ec953` |

