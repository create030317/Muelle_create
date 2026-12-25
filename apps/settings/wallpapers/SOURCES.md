# Wallpaper assets

Only the small JPEG previews are bundled in Settings. Selecting a wallpaper
fetches its original from this public repository and caches the verified file.
Opening the gallery does not download originals; cached selections work offline.

## Publishing and adding images

- Commit and push `apps/settings/wallpapers/` to `main` before distributing the
  app that references new images. The downloader uses this directory on
  `raw.githubusercontent.com`; no token or user setup is required.
- Keep published files at the root with their original bytes so older app
  versions retain their verified download URLs. A first replacement uses the
  same filename in `replacements/`. If that replacement is already published,
  preserve it and add the next version as `desktop-NN-v2.jpg` (then `v3`, etc.).
  The generated catalog points new apps to the latest versioned path while
  older apps keep their existing URL and checksum.
- Append new wallpapers with new IDs; do not rename or reuse a published ID.
- Run `python scripts/prepare-wallpapers.py --import-directory <folder>` to append
  JPEGs, generate previews up to 400 × 400 without distortion and update the
  native integrity manifest and frontend catalog. Add the new display names in
  all nine Settings translations. `--check` verifies generated assets.

The 38 active wallpapers total **35,514,895 bytes** and are excluded from the
executable. The bundled previews total **493,178 bytes**, with metadata removed
and JPEG quality 82. The actual installer size also depends on code and
compression.

## Provenance and integrity

Images 01–12 were originally downloaded on 2026-11-23 from
[the requested gallery](https://openvid.dev/images/backgrounds/desktop/).
Replacements for IDs 02, 03, 05–08, 10 and 12 were supplied by the maintainer
on 2026-11-26; they use `replacements/` paths so older app versions can still
download the original bytes at the root. The new ID 08 replacement uses
`replacements/desktop-08-v2.jpg`; the previous replacement remains unchanged
for older app versions. Image 02 was converted from PNG to JPEG. Images 13–20
were supplied by the maintainer on 2026-11-24, and 21–24 on 2026-11-26.


Images 25–38 were downloaded on 2026-12-24 from the public GitHub repository
[LAYTAT/macOS-Wallpapers](https://github.com/LAYTAT/macOS-Wallpapers/tree/fae15d0c4fc58790bc93de33699e0adbb0ca987f)
at commit `fae15d0c4fc58790bc93de33699e0adbb0ca987f`, a collection of Apple macOS default wallpapers and
Apple desktop pictures. Their underlying artwork remains Apple's copyright;
they are collected here for users to select as desktop backgrounds. To keep
repository size manageable and suit 16:9 desktops, the six 5120 × 2880 landscape
originals were re-encoded as progressive JPEG quality 90 with metadata removed,
and the eight 6016 × 6016 square originals were center-cropped to 16:9 and
downscaled to 5120 × 2880 with the same encoding.

| File | Original source/name | Bytes | SHA-256 |
| --- | --- | ---: | --- |
| desktop-01.jpg | openvid.dev / desktop-01.jpg | 60977 | 1f1fbbf15e3b8ba121efaad287d0911abdf2db3bbf50f721caa881675facc7be |
| desktop-02.jpg | replacements/desktop-02.jpg | 144898 | 00526e782eeaea20132b7bb65da8c4f77964ed7c02aaa6fcb7e38c159331f3de |
| desktop-03.jpg | replacements/desktop-03.jpg | 2492611 | 511e766702a38926d6b57bb1a6baaf2bb2148c6cd6028d808f4195ebb9fe1648 |
| desktop-04.jpg | openvid.dev / desktop-04.jpg | 44823 | c64f72dd33fafe6ab61dc5d6a92cea88f672db2b3f88b284683c8e468012b8d2 |
| desktop-05.jpg | replacements/desktop-05.jpg | 430361 | 5bd13d7e471b3bc9fd564ae12c758654e96ad64c1df97c7e876c4c332dbb87c4 |
| desktop-06.jpg | replacements/desktop-06.jpg | 747688 | 13291f01dbeabcd274e9930ea93c32fef131712b94e565a4531f14126327b180 |
| desktop-07.jpg | replacements/desktop-07.jpg | 825828 | 84f9d7536c3f0b7541794370666bfb1dc7655f778621955be2c9159412f63823 |
| desktop-08.jpg | replacements/desktop-08-v2.jpg | 1298668 | 5712543ab6315ce1f017c26380a495786098ac598430d3baff5f749bb519eec4 |
| desktop-09.jpg | openvid.dev / desktop-09.jpg | 136765 | cbeba7964d5850f9dc53787069b091fe6b55e5064d607e89fc431e961fc7eccf |
| desktop-10.jpg | replacements/desktop-10.jpg | 582622 | 0c8d34965afc80caef2b1b87016963e2e5bc1305d7212816e66611438aadb7fa |
| desktop-11.jpg | openvid.dev / desktop-11.jpg | 17350 | 55496164efe3f7dceba85b0f7a742007c76bcd95c7da47bf2796b58a631c5919 |
| desktop-12.jpg | replacements/desktop-12.jpg | 255542 | a7b6b1e7920ad48bdc3c5c2f08ddc2d270683c0ae997d41c1128a792aa373063 |
| desktop-13.jpg | puente-de-san-francisco_4k.jpg | 1116810 | 3e562bda256553446d31296ef8d3f3b64b3e35169bee99f33c2ab9ca57e66cc5 |
| desktop-14.jpg | wallhaven-4dl79j.jpg | 781334 | 9a5eeccc2af619fccc3f2c2323fdd22efeb47b9b07a1f4ddde618b3cfb442af7 |
| desktop-15.jpg | wallhaven-72pgxv.jpg | 447496 | 509e5ea32487225983934872d16c5f7759d6e15ff1800fc358f6192c0b8e474a |
| desktop-16.jpg | wallhaven-9mm2mk.jpg | 1659618 | bda1763944c7d81812c0ab8e4ba625bd172e1cce967baa7e91df444f1f86dbc6 |
| desktop-17.jpg | wallhaven-jxv78q.jpg | 773773 | 10034d79cf1ed2fc560d080e647f103de19750483fd70a616a01bd9d2cc7792a |
| desktop-18.jpg | wallhaven-lm38ep.jpg | 1128899 | 017f35b04eb39b997f74957395ec439ae3f583b94df491cfb13c8b39e51212aa |
| desktop-19.jpg | wallhaven-odgmrl.jpg | 1203432 | f1e0922fedac9fd5c060cf2eabaff40cf369ab65f10ea0ffb3db65e91c46a60b |
| desktop-20.jpg | wp7045248-tokyo-night-anime-wallpapers.jpg | 413070 | 37c2fc28a43e784690e9aa35626e42750ad58505fc60b01302df06f8e414aa38 |
| desktop-21.jpg | supplied by maintainer / 2026-11-26 | 2009789 | 521071811482fda9bf72b843f7a3dab5444cbfd53422ffcd028216a1f0eaadf0 |
| desktop-22.jpg | supplied by maintainer / 2026-11-26 | 1649287 | 182c95ad5be67fbbf8e4520d0654cf686f838bd470e1325b31ae7b9f31067aa7 |
| desktop-23.jpg | supplied by maintainer / 2026-11-26 | 489699 | a28ab3d3ebc53f01eb36f1c857956d7de5cea59512e8e1827e45b3c550f82be5 |
| desktop-24.jpg | supplied by maintainer / 2026-11-26 | 963496 | c9db2f8fc150856a0e1c0f802596cdcc5034f6257ac07cb4f83b85815e4e55f6 |
| desktop-25.jpg | LAYTAT/macOS-Wallpapers / 11-0-Color-Day.jpg | 1379873 | 1de572705212109c44ce1993938cb49095b6c20e468b5c4c39567a023d346b81 |
| desktop-26.jpg | LAYTAT/macOS-Wallpapers / 11-0-Big-Sur-Color-Night.jpg | 2221944 | 1ba3cd35e90e6b18b3d54babfaf569cca59b717c5f83274a7baedebef39e68e2 |
| desktop-27.jpg | LAYTAT/macOS-Wallpapers / 13-Ventura-Light.jpg | 847600 | aeef73a0056966948a0c2d0bf4deb9a3c83c81d0f09f8793fb38d97c7ec6d323 |
| desktop-28.jpg | LAYTAT/macOS-Wallpapers / 13-Ventura-Dark.jpg | 736908 | e9cce00cb3a698339181277702b589c25153188e3ebe5ba1de75735a9150e58b |
| desktop-29.jpg | LAYTAT/macOS-Wallpapers / 14-Sonoma-Light.jpg | 749783 | 766e2cfb829e812bae7e25186a94ac22c9e315a04f0a5a8d296499c9e0d129b0 |
| desktop-30.jpg | LAYTAT/macOS-Wallpapers / 14-Sonoma-Dark.jpg | 644496 | be5aa7cb995a73e2e3fa7453fc8293a546958ce3e003ddb63d3cae240ea68c72 |
| desktop-31.jpg | LAYTAT/macOS-Wallpapers / 15-Sequoia-Dark-6K.jpg | 424426 | cee4af66f8b8ed7dcf7fd84ef892d6b6a043e8c88d7d4a8a2a0ebb36d93a3602 |
| desktop-32.jpg | LAYTAT/macOS-Wallpapers / 15-Sequoia-Light-6K.jpg | 417452 | 4db349f06a5d462a2fa7445ffeb3f7f91903ef91eb80a82c9ed1a7b1cc7eef36 |
| desktop-33.jpg | LAYTAT/macOS-Wallpapers / Abstract Shapes.jpg | 1569310 | 39c13120dd3a6b3c11a6f5e2d699ca797ef1595990e43308b24ea479743f2811 |
| desktop-34.jpg | LAYTAT/macOS-Wallpapers / Desert 1.jpg | 1775592 | 8b8265eb47dcbf37238b8ac1038018ea7573b9df8be3d43314ad9898af2b989a |
| desktop-35.jpg | LAYTAT/macOS-Wallpapers / Rolling Waves.jpg | 1058773 | ac02e3cfdbf08c2c35e5c8613bb861d535c45033709c663bd6a5905864b21502 |
| desktop-36.jpg | LAYTAT/macOS-Wallpapers / Wave.jpg | 2228125 | 85e38863889aa515914561daca5d1bd84d4fea8a14e980a0db5fcdd3dd32114f |
| desktop-37.jpg | LAYTAT/macOS-Wallpapers / Lake.jpg | 847150 | 394ebffdfc7f8788caf6b36f4183b040f20e8fcaab5bb12b2e45ce93ed681b6c |
| desktop-38.jpg | LAYTAT/macOS-Wallpapers / Foggy Forest.jpg | 938627 | 320bd1fd9fcb299b682a0232c87fe0a259c90f75e836289a1e2748e81118ccda |

Downloads have a five-second connection timeout and thirty-second total timeout,
accept only the fixed HTTPS origin without redirects, and check exact size and
SHA-256 before publishing the cached file. Failed downloads leave the current
Windows wallpaper and prior cache untouched. No shell commands or executables
are downloaded or launched.
