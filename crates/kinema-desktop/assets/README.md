# Bundled desktop assets

The app loads these through `src/ui/primitives/assets.rs`.

- **TMDB logo**: existing, unchanged; source URL and terms are in root `NOTICE`.

## Service logos

`logos/` holds the marks Settings › Services shows beside each service, drawn in
full colour with `img(..)` (32 px slot). They identify the service only; the
marks belong to their owners and are not covered by this project's license (see
root `NOTICE`). Copied from `docs/proposals/design-language/assets/logos/`.

- **`tmdb-square.svg`**: TMDB's official square logo, unmodified (SHA-256 equals
  the hash in its themoviedb.org asset URL).
- **`cinemeta.svg`**: the Stremio mark (Simple Icons path, CC0) in Stremio's
  purple-to-blue gradient, for Stremio's Cinemeta catalog.
- **`os.svg`**: the OpenSubtitles mark from its official SVG
  (opensubtitles/vlsub-opensubtitles-com), filled white for dark surfaces.
- **`rd.svg`**, **`ad.svg`**: Real-Debrid and AllDebrid, traced to SVG from their
  official app icons.

`cinemeta.svg`, `os.svg`, `rd.svg` and `ad.svg` carry a `width`/`height` of
32 px (the design-lab copies have none): GPUI rasterizes an `img` SVG at its
intrinsic size times two, so this keeps them sharp and anti-aliased at 1x and
2x instead of sampling a 1000+ px raster down to 32 px. Nothing else changed.

## Lamp fonts and icons

Written by `packaging/generate-lamp-fonts.py` and
`packaging/generate-lamp-icons.py`, which pin each source by URL and SHA-256.
See [the design-language proposal](../../../docs/proposals/design-language/README.md#assets).

- **Mona Sans 2.027**: unmodified `fonts/static/ttf/MonaSans-{Regular,Medium,SemiBold,Bold}.ttf`
  and `OFL.txt` (as `fonts/OFL-MonaSans.txt`) from github/mona-sans tag v2.0.27
  (commit 0f7dc66ddd766605eb0e75c3f47bf9d1dd38ceca).
- **Archivo 2.001**: `fonts/Archivo{Condensed,Expanded}-*.ttf` are static instances of
  google/fonts `ofl/archivo/Archivo[wdth,wght].ttf` (commit
  214da10a99e5a6d390cb7465c4bd217f4d3f41ce), renamed and subset; `fonts/OFL-Archivo.txt`
  is that commit's `OFL.txt`.
- **JetBrains Mono 2.304**: https://github.com/JetBrains/JetBrainsMono/releases/download/v2.304/JetBrainsMono-2.304.zip
  `fonts/ttf/JetBrainsMono-{Regular,Medium}.ttf`, unchanged; `OFL.txt` is retained
  as `fonts/OFL-JetBrainsMono.txt` (SIL OFL 1.1).
- **Phosphor 2.1.1**: `icons-lamp/` (366 normalized SVGs, 61 glyphs) from the
  `@phosphor-icons/core` 2.1.1 npm package; its `README.md` lists the mapping and
  checksums of the source package. The SVGs are regenerated, not checksummed here.

## Motion sprites

- **`motion/spinner-arc.svg`, `motion/spinner-track.svg`**: original Kinema
  drawings (Apache-2.0), the `Spinner` arc and its faint track ring as
  `currentColor` strokes on a 24 px grid. The arc is rotated as a sprite
  (`svg().with_transformation`), so it is rasterized once and never relaid out.

`packaging/test_assets.py` checks the faces (static, names, weights, `tnum`)
and that every icon file is a bare `currentColor` path SVG. SHA-256 below
covers the shipped font and logo bytes, not a claim of upstream signed
provenance.

## SHA-256

```text
a0bf60ef0f83c5ed4d7a75d45838548b1f6873372dfac88f71804491898d138f  fonts/JetBrainsMono-Regular.ttf
30f0c136e3c88e422d0791acd97238870f9054a9729bc34cf2ff0d4ed8cac4ad  fonts/OFL-JetBrainsMono.txt
8e7b30f73a4020692ccca9c88bafe5dcb6f8a62a4c6bc55cd9ba82bb2cd95f6c  tmdb-logo.svg
d537fb228cf3ded904ef09b136fe3fec72548ebc1fea3fbbd1ad9e36364db38b  logos/tmdb-square.svg
95e79dca23216c7d49ca98a166fe36903f4bbe893e16e388db622e170f24e2e4  logos/cinemeta.svg
8d7481f6578206076d19c8a7c39d6f7dd95067b00fc18780edd5fdb214ce907c  logos/os.svg
874d2c155cb4209b90cce802e9bed4c85b010880425a9341e84bc7a5d8b1146f  logos/rd.svg
9b5c452e15c3c050da944aadb4e99541187b517ea335867701e1725ce3cd0827  logos/ad.svg
5ccaea90ac9d61a1503efb7b138bf4440313e7214432bdaa584189aba177e807  fonts/MonaSans-Bold.ttf
e5c608f35644eecba539cc37fdaa6cbe04a28ad780f0cfa85637779bdc7ef414  fonts/MonaSans-Medium.ttf
ae4eb31f8cd332260a698b6a4391d5fff079e818c152d31d686ac0e1533cc0fa  fonts/MonaSans-Regular.ttf
67636cd715fc8637df3d0f215f478af37924fa3f2c9ee0d3ed8f3147211811f2  fonts/MonaSans-SemiBold.ttf
64bccfe471bd8c126aea026da3a8799159716ec1aae0784a115df1a02104c8fe  fonts/ArchivoCondensed-ExtraBold.ttf
919eb8842cc3c46c6ddf0da4e2f688ed0cdffab65b15384515ba2d86ab7a37de  fonts/ArchivoCondensed-Heavy.ttf
7084a53f0eebfa75c96b9689d8c6386cb2ce765264c9fbe1180dd9e44e555712  fonts/ArchivoExpanded-SemiBold.ttf
31c92d01a8a08528b718a43addf0ad3df0af2ca4b7b3290a452f70f358e14d3d  fonts/JetBrainsMono-Medium.ttf
9261dcb61fb5e3c587d50d7a9fdae12bc7422d8822d7ac06b8f34550479575de  fonts/OFL-MonaSans.txt
108b4e57c9c796d3d38d0428ca7ee39de47ad93187302718d9b2d8864b9b716b  fonts/OFL-Archivo.txt
b5b1f1da112d18ea2147decfd48ddc1bf2b5aeb6c265381579340e95b15a2bb2  icons-lamp/LICENSE-phosphor.txt
9fb990fa8be6bf6882e578b97ded20961a481825c4fc81e77b5e7b201a81372e  motion/spinner-arc.svg
c250fb1727eef9067e53637955a66851484b37487b8d806d537ca5207afc4234  motion/spinner-track.svg
```

Verify from this directory: `awk 'NF == 2 && length($1) == 64' README.md | sha256sum -c -`.
