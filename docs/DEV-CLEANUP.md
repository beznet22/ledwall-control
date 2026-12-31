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
| Toolchain (installed 2026-12-31 for M0): Rust 1.101.0 (MSVC) | `%USERPROFILE%\.cargo`, `%USERPROFILE%\.rustup`; user PATH entry `%USERPROFILE%\.cargo\bin` added | `rustup self uninstall`; remove the PATH entry | `cargo`/`rustc` not found; PATH clean |
| Toolchain: CMake 4.5.2 (portable) | `%LOCALAPPDATA%\Programs\CMake\` (+ `bin` added to user PATH) | Delete folder; remove PATH entry | `cmake` not found |
| Toolchain: VS Build Tools 2022 + Windows SDK (system-wide) | `C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools` (MSVC 14.44.35207) + `C:\Program Files (x86)\Windows Kits\10` (SDK 10.0.26100). Note: first pass installed only the 1.3 GB shell; a modify pass completed the toolset 2026-12-31 | VS Installer → uninstall "Visual Studio Build Tools 2022"; then remove leftover "Windows Software Development Kit" via Apps settings if present | `vswhere -all` empty; no `link.exe` under VS dirs |
| OBS deps downloads/extractions (M0 shim spike) | `%TEMP%\opencode\obsdeps\` (windows-deps 64 MB + windows-qt6 249 MB + obs-studio-33.0.3 source zips, extracted `deps\`/`qt6\`/`src\` incl. libobs build tree) | Delete folder (after final push verified) | Folder absent |
| Toolchain downloaders | `%TEMP%\opencode\toolchain\` (`rustup-init.exe`, `vs_BuildTools.exe`, `cmake.zip`, `cmx\`) | Delete folder | Absent |
| Plugin repo clone (stable) | `C:\Users\Public\led-wall-control\` (moved from `%TEMP%` 2026-12-31; `origin` = beznet22/ledwall-control) | Delete folder **only after** final push verified clean | Folder absent; GitHub repo has final commits |
| Tailscale (if installed for §14A spikes) | System install + daemon state | Official uninstaller / `tailscale logout` first, then uninstall; remove node from tailnet (admin console) | `tailscale` absent; device gone from console |
| Temp working dirs | `%TEMP%\opencode\` (`ledpkg\`, `ghdl\`, `led-aot*.exe`, `wt-v113` remnants if any, dbg/test logs, `synth_edid.bin`, `edidgen.mjs`, `cargo-*.log`) | Delete `%TEMP%\opencode\` subtree (after final push verified) | Folder absent |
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
1. `Get-Command gh, cargo, rustc, cmake, qmake, tailscale` → all absent; `vswhere -all` → `[]` (except any §2-keep decisions).
2. `cmdkey /list` → no `gh:` / project entries.
3. PATH (user + system) → no project/toolchain entries added by this project.
4. `%APPDATA%\obs-studio\user.ini` → owner-approved defaults.
5. EDID_OVERRIDE key → owner's decision recorded above.
6. GitHub: both repos show final commits; no unpushed work remains in any local clone
   (clones in `%TEMP%` are deleted only after a clean `git status` + push).
7. Record completion date + verifier in PROGRESS.md.
