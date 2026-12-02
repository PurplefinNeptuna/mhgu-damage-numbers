# Damage Numbers r51: testing

r51 checks less at start: only the build ID and the 8 bytes each hook replaces, so a plugin that
changes code near one of its hook sites no longer turns it off. Nothing a player sees should change.
A short run with the Frontier Style weapon mods (`0-mhgu-sdk` loading first) confirms it.

## Steps

1. On MHGURecomp, set Style to Wilds. Open **Options > Mod Options > Damage Numbers** and turn
   Random hit types on. The preview's numbers have a dark outline on every side, and it stays
   the same thickness while the numbers rise.
2. Set Style to Rise: a thicker black outline, steady as the numbers rise. The digits are a
   little narrower than on Eden. Set Style to Classic: the same as r48.
3. Hunt for a few minutes in Wilds and in Rise style. Numbers look as in steps 1 and 2.
4. After closing the game, `recomplog.txt` has no `damage_numbers.nro` line with `(null page)`.
5. On Eden, Wilds and Rise numbers look the same as in r48.

## Log lines

MHGURecomp's `recomplog.txt` shows these lines. The last one is Recomp's own warning; the rest are the mod's info lines.

| Line | Meaning |
| --- | --- |
| `[damage-numbers] r51 loaded: 11 Forge hooks` | Started with every hook installed |
| `[damage-numbers] settings and help added to Purple-lib` | Purple-lib took the page and its seven topics |
| `[damage-numbers] settings saved` | The INI was written (Save settings, closing the page after a saved row changed, or Restore defaults on the page) |
| `[damage-numbers] Save failed: ...` | The INI could not be written; the settings stay for this session |
| `Purple-lib API version N is older than the supported 3` | An older Purple-lib called the mod: install r17 or later |
| `Purple-lib refused the registration` | Send the log |
| `damage_numbers.nro: ... (null page) by code at +0x...` | Recomp caught the mod writing at a null address: send the log |
