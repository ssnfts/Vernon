# Bundled interface fonts

Embedded into the `vernon` binary by `app/src/theme.rs` (`include_bytes!`)
and registered once at start-up. If a file fails the structural check in
`theme::font_looks_valid`, that family falls back to egui's bundled Hack /
Ubuntu fonts.

All three are under the SIL Open Font License 1.1; each licence text is
kept beside the font, unmodified. The fonts are redistributed unmodified
under their original file contents (only the file names were simplified:
square brackets are awkward in paths).

Source: the `ofl/` directory of <https://github.com/google/fonts>, pinned to
commit `5026800714d07231937d92eb4cceabf06e05d74e`, downloaded 2026-11-30
from `raw.githubusercontent.com`. The git blob ids match the GitHub contents
API for that commit.

| File | Upstream path | Role | Size (bytes) | SHA-256 |
|---|---|---|---:|---|
| `SpaceGrotesk-wght.ttf` | `ofl/spacegrotesk/SpaceGrotesk[wght].ttf` | headings | 136676 | `acad6de1fc93436f5c0f1f4137751ef04f1aea3063e7036535970ffcfbd79f72` |
| `Inter-opsz-wght.ttf` | `ofl/inter/Inter[opsz,wght].ttf` | body, controls | 876576 | `29160a80ff49ddcab2c97711247e08b1fab27a484a329ce8b813d820dc559031` |
| `IBMPlexMono-Regular.ttf` | `ofl/ibmplexmono/IBMPlexMono-Regular.ttf` | values, units, logs, paths | 135580 | `6a3412f058c7d8dfd9170c41e85ade48e5156ecb89356110ca57a0a27734af46` |
| `OFL-SpaceGrotesk.txt` | `ofl/spacegrotesk/OFL.txt` | licence | 4495 | `564ce565c371c5e5bbf286006565a7c9aa55a9f56e7ca58d56e05d649dd61a72` |
| `OFL-Inter.txt` | `ofl/inter/OFL.txt` | licence | 4377 | `5b9321a4298cfeb6b34354164a1c3afc3db114569984c502b9b35d988fd58c57` |
| `OFL-IBMPlexMono.txt` | `ofl/ibmplexmono/OFL.txt` | licence | 4456 | `7e6b2818edbd8f6a01ae80641cc8f16a51080d08fb4e532be3a0b6f74adb07da` |

Copyright lines (from the licence files):

- Space Grotesk: Copyright 2020 The Space Grotesk Project Authors.
- Inter: Copyright 2020 The Inter Project Authors.
- IBM Plex Mono: Copyright © 2017 IBM Corp., Reserved Font Name "Plex".
  The font is not modified, so the reserved name may be kept.

The two variable fonts render at their default instance, because egui does
not set variation axes: Inter at weight 400 / optical size 14, and Space
Grotesk at weight **300 (light)**, not the medium weight the type spec asks
for. google/fonts ships Space Grotesk only as a variable font; a static
Medium file would have to come from the upstream project and needs its own
approval.

Verify after a re-download:

```powershell
Get-FileHash app\assets\fonts\*.ttf -Algorithm SHA256
```
