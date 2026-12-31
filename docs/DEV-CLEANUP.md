# Dev-environment cleanup — borrowed laptop checklist

This project is developed on a laptop that **does not belong to the project owner**
(church service machine). Everything below is an artifact *this project* has placed or
will place on it, with its removal method and verification. Run top-to-bottom when work
here is finished; check off in [PROGRESS.md](PROGRESS.md) with the date. **§3 is do-not-touch**
without the laptop owner's explicit say-so.

## 1. Credentials & logins (remove first)
| Artifact | Location | Removal | Verify |
|---|---|---|---|
| gh-cli login (`beznet22`) | Windows Credential Manager `gh:_refreshable:github.com:beznet22` | `cmdkey /delete:"gh:_refreshable:github.com:beznet22"` | `cmdkey /list` shows no `gh:` lines |
| gh config/data | `%APPDATA%\GitHub CLI`, `%LOCALAPPDATA%\GitHub CLI` | Delete folders | Folders absent |
| Future: Rust publish/registry tokens, Tailscale auth keys | credential store / plugin settings | Revoke at issuer + delete store entries | Store listing clean |

## 2. Project-installed software & files (this project only)
| Artifact | Location | Removal | Verify |
|---|---|---|---|
| Portable gh-cli (reinstalled for pushes) | `%LOCALAPPDATA%\Programs\gh\gh.exe` | Delete folder | `Get-Command gh` empty |
| OBS LED profile + collection installed by setup-app tests | `%APPDATA%\obs-studio\basic\profiles\LED_Wall_2304x512`, `…\scenes\LED_18x2_2304x512_RGB_v3_Master.json` | **Owner decision** (see §3): these are also the live service setup — remove only if owner no longer needs them; `user.ini` reset to `Untitled` first if removed | Owner confirms |
| EDID override (registry) | `HKLM\…\Enum\DISPLAY\*<NOVE45E>*\Device Parameters\EDID_OVERRIDE` | Run reset (`reset_edid_override.ps1` from led-l2-protocols, or plugin helper `reset` ≤v0.2) elevated; driver restart flickers screen | Key absent; 2304×512 mode still offered by processor's own EDID or owner accepts reset |
| Desktop buttons | `%USERPROFILE%\Desktop\LED Wall Update.lnk`, `LED Wall Reset - Install.lnk`, `LED Wall Uninstall.lnk` | Delete `.lnk` files (or keep if owner uses them — owner decision) | Absent from Desktop |
| Setup payload + shim | `%LOCALAPPDATA%\LEDWall\` (`led-wall.cmd`, `make_shortcuts.ps1`, tools) | Delete folder | Absent |
| Config backups from installs/tests | `%USERPROFILE%\led-obs-backups\` | Delete folder | Absent |
| Toolchain (when installed for M0+): Rust | `%USERPROFILE%\.cargo`, `%USERPROFILE%\.rustup`, PATH entries | `rustup self uninstall`; remove PATH entries | `cargo` not found; PATH clean |
| Toolchain: VS Build Tools / CMake / Qt6 / obs-deps downloads | System-wide (VS) + download caches | VS Installer → uninstall Build Tools workload; delete Qt/obs-deps download dirs + `%TEMP%` extracts | `cmake`/`qmake` absent; vswhere shows none |
| Tailscale (if installed for §14A spikes) | System install + daemon state | Official uninstaller / `tailscale logout` first, then uninstall; remove node from tailnet (admin console) | `tailscale` absent; device gone from console |
| Temp working dirs | `%TEMP%\opencode\` (`led-wall-control` clone, `ledpkg\`, `ghdl\`, `led-aot*.exe`, `wt-v113` remnants, dbg/test logs) | Delete `%TEMP%\opencode\` subtree (after final push verified) | Folder absent |
| led-l2-protocols build byproducts | `dist\`, `release-staging\` in the repo clone (gitignored) | Delete both folders | Absent; `git status` clean |
| Bun (pre-existing on this laptop) | `%USERPROFILE%\.bun` | **Leave** unless owner wants it gone — predates plugin work | — |

## 3. Pre-existing church/owner state — DO NOT TOUCH without owner consent
- OBS itself and the **live** profile/collection content (camera capture-card binding,
  Scripture/FreeShow browser source + its key, border state) — restored byte-identical
  after the 2026-12-30 install test (hash-verified); this is the service setup.
- The NovaStar processor's stored 18×2 layout and NovaLCT installation.
- ATEM Mini Pro settings/stream key (device-side, not on this laptop).
- Windows user account, other applications, and personal files.

## 4. Final verification pass
1. `Get-Command gh, cargo, cmake, qmake, tailscale` → all absent (except any §2-keep decisions).
2. `cmdkey /list` → no `gh:` / project entries.
3. PATH (user + system) → no project/toolchain entries added by this project.
4. `%APPDATA%\obs-studio\user.ini` → owner-approved defaults.
5. EDID_OVERRIDE key → owner's decision recorded above.
6. GitHub: both repos show final commits; no unpushed work remains in any local clone
   (clones in `%TEMP%` are deleted only after a clean `git status` + push).
7. Record completion date + verifier in PROGRESS.md.
