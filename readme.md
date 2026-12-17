# paraglider_re

Rust rework of the SKSE plugin of
[Skyrim's Paraglider](https://www.nexusmods.com/skyrimspecialedition/mods/53256)
for Skyrim SE / AE, built on
[CommonLib-SkyrimLib](https://github.com/SARDONYX-forks/CommonLib-SkyrimLib).

## Install

Requires [SKSE](https://skse.silverlock.org/),
[Address Library](https://www.nexusmods.com/skyrimspecialedition/mods/32444) and the
original mod (meshes, animations, `Paragliding.esp`, behavior patch run through
Nemesis, Pandora or D Merge). Works with *Skyrim's Paraglider - ONE*.
[SKSE Menu Framework](https://www.nexusmods.com/skyrimspecialedition/mods/120352) is optional.

Place this mod **below** every other paraglider mod, so that its `Paraglider.dll` wins:

```text
SKSE/Plugins/Paraglider.dll        # replaces the original / NG plugin
SKSE/Plugins/paraglider_re.pdb     # optional, for crash loggers
SKSE/Plugins/paraglider_re/config.json    # settings, created at the first start
SKSE/Plugins/paraglider_re/locales/*.json # languages
```

### Settings of the older plugins

Nothing is imported by itself. The menu has two buttons for `Paraglider.ini` of the original / NG
version:

- *Import* takes over speeds, keys, glide mode, open only when falling, `FALLSTATE` sections and
  form ids. It is disabled when there is no such file. Settings the INI does not contain keep their
  value. Note that the NG default
  `bEnableToggle=False` means "glide only while held".
- *Export* writes the current settings to the INI; comments and unknown keys stay. The INI can only
  store a press of one key per device, so other bindings are left out.

## Use

Press E (gamepad: A) in the air to open, again to close. A press while still rising opens the
glider at the top of the jump.

Settings: SKSE Menu Framework > Paraglider > Settings. Changes apply at once and are saved
to `paraglider_re/config.json`. Only the JSON file has `gliderItems`, `galeEffects` and the list of
`fallStates`; use *Reload JSON* after editing it.

With `autoGiveGlider` (off by default) a missing glider is added to the inventory when the key is
pressed in the air, and opens at once. The item is the first entry of `gliderItems` in the load
order.

`glideCost` (`unchanged`, `on`, `off`) switches the stamina / magicka cost and the lift cooldowns of
*Skyrim's Paraglider - ONE* and keeps them that way, instead of Shift + equipping the glider.
`unchanged` leaves them alone.

### Keys

Keyboard / mouse and gamepad each have a *Record* button: press one key or up to 4 together, then
release them. Next to it, choose press, double tap, triple tap or long press. *Glide* chooses between
"press to open, press again to close" and "only while held".

```json
"keyboardBinding": { "combo": ["LShift", "E"], "gesture": "press" },
"gamepadBinding": { "combo": { "keys": ["DpadUp"], "taps": 2 }, "gesture": "press" },
"tapWindowSeconds": 0.25,
"holdSeconds": 0.5
```

Keep a press of the Activate key (E) for the keyboard when using the stamina / magicka cost of *ONE*: its script
closes the glider by tapping that key once.

### Languages

English is built in and the default. Every file in `SKSE/Plugins/paraglider_re/locales/` is another choice of
*Language* in the menu, named after the file. To add one, copy `ja-JP.json` to for example
`fr-FR.json` and translate the right-hand side of each line; keep names in braces like `{error}`.
Missing lines are shown in English. The name in the menu list changes at the next start, and
*Reload JSON* reads an edited file again.

Non-Latin scripts need their font enabled in `SKSEMenuFramework.ini`, such as `EnableJapanese`.

## How it differs from the original

| Original / NG | Here |
| --- | --- |
| The key flips a flag even on the ground, so the next press may do the opposite | Only presses in the air count |
| `StartPara` is dropped by the behavior graph outside of its fall states | Repeated until accepted, then the fall state is forced |
| `hasParaGlider` can be 0 although a glider is carried | The inventory is checked and the variable is repaired |
| The fall can be slowed although the glider is not open | Slowed only while the graph reports `bParaGliding` |
| Fall distance is reset only on closing, so landing can kill | Reset every frame while gliding |
| Speed change depends on the frame rate | Based on time |

From the NG version: toggle / hold, own keys for keyboard and gamepad, open only when falling, and
speeds by animation variable (`FALLSTATE`). `iRegisterDelay` is not needed anymore.

## Build

```sh
cargo test --workspace
cargo xtask build                                 # debug build -> build/mods/paraglider_re
cargo install-bin "D:/path/to/MO2/mods/paraglider_re" # release build into the mod folder
cargo release 0.1.1-beta.1                        # test, set version, commit, tag and push
cargo release --patch                             # or --minor / --major: raise the current version
```

`cargo release` needs a clean `main` branch; with `--no-push` everything stays local. The C runtime is
linked statically, so players do not need the Visual C++ Redistributable.

Files in `mod/` are copied over the output. Changed `Nemesis_Engine` files would go there
too; none are needed at the moment.

## License

GPL-3.0-or-later. Based on the MIT-licensed original by Loki.
