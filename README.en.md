<div align="center">

<img src="docs/logo.png" width="96" alt="Mire logo">

# Mire

**A customizable crosshair on top of all your games, on Windows.**

[![Latest version](https://img.shields.io/github/v/release/MasterBougli/mire?label=version&color=34d399)](https://github.com/MasterBougli/mire/releases/latest)
[![Checks](https://github.com/MasterBougli/mire/actions/workflows/ci.yml/badge.svg)](https://github.com/MasterBougli/mire/actions/workflows/ci.yml)
![Windows 10 and 11](https://img.shields.io/badge/Windows-10%20%7C%2011-0078d4)
![Written in Rust](https://img.shields.io/badge/Rust-2024-b7410e)

[**Download Mire**](https://github.com/MasterBougli/mire/releases/latest) · a single file, nothing to install

[Français](README.md) · **English**

<img src="docs/reculs.gif" width="560" alt="Animated crosshairs reacting to the left click">

</div>

## What Mire does

- **Crosshairs made of layers**: cross, dot, circle, square, triangle, diamond, chevron,
  circle arcs or image, stacked like in a drawing program, with outline, color, opacity
  and rotation. Drag the layers in the list to choose which one goes on top, and select
  several of them (Ctrl + click or Shift + click) to adjust them at once.
- **A glow**: a soft light around a layer, for a neon look that stays visible on busy
  backgrounds.
- **One color per arm**: each arm of the cross can have its own color. The "Split the
  arms into layers" button goes further: each arm becomes a layer, with its own outline,
  animation and place in the order.
- **Animations**: an arm that rises when you shoot, a circle that opens, a color that
  turns red while firing. Each arm of the cross can move on its own, and a single layer
  can combine up to four animations.
- **Keyboard animations**: the crosshair opens when you jump (Space), tightens when you
  crouch (Ctrl)… with the key of your choice.
- **A library** of 57 ready-made crosshairs, including 22 recoil crosshairs. These are
  visual effects driven by your mouse: they do not follow the game's real recoil.
- **One crosshair per game**: Mire switches to the right profile as soon as the game
  window comes to the foreground.
- **Another crosshair while aiming**: as long as the right button is held, Mire shows a
  second profile, for example a thinner crosshair for the scope.
- **One crosshair per weapon**: the keys 1, 2, 3… of your choice switch profiles.
- **The profile name on screen**: when Mire changes crosshair, its name is shown for one
  second below the crosshair.
- **Valorant and CS2 codes**: import a Valorant or Counter-Strike 2 crosshair code, or
  export yours to these games.
- **Tidy profiles**: sort your profiles into folders and find them with the search bar.
- **Automatic backups**: Mire keeps the last 10 versions of your configuration, restored
  in one click.
- **Updates**: Mire checks by itself whether a new version is out, tells you near the
  clock and installs it in one click. A "What's new" window then sums up what changed.
- **In French or English**, with color palettes for color-blind players.
- **Light**: when nothing moves, the overlay redraws nothing and uses no processor time.

## Preview

The screenshots below show the French interface; the English one has the same layout.

<p align="center">
  <img src="docs/editeur.png" alt="The editor: layers on the left, preview on a background in the middle, layer settings on the right">
</p>

The editor: the layers on the left, the preview in the middle (on a dark or light
background, a scene, or your own screenshot of the game), and the layer settings on the
right, here two animations on the same cross. Hold the mouse button on the preview to
test the animations.

<table>
  <tr>
    <td width="50%"><img src="docs/bibliotheque.png" alt="The crosshair library"></td>
    <td width="50%"><img src="docs/profils.png" alt="The profiles page with the linked games"></td>
  </tr>
  <tr>
    <td align="center"><b>Library</b>: hover over an animated crosshair to see it move.</td>
    <td align="center"><b>Profiles</b>: folders, search, linked games and sharing.</td>
  </tr>
  <tr>
    <td colspan="2"><img src="docs/options.png" alt="The options: language, aiming, crosshair per weapon"></td>
  </tr>
  <tr>
    <td colspan="2" align="center"><b>Options</b>: language, crosshair while aiming and crosshair per weapon.</td>
  </tr>
</table>

## Install

1. Download `mire.exe` from the
   [Releases](https://github.com/MasterBougli/mire/releases/latest).
2. Run it. Mire sits next to the clock and the settings window opens. On the first
   launch, an assistant guides you in three steps: your crosshair, your game and your
   shortcuts.
3. Pick a crosshair in the **Library**, then adjust it in the **Editor**.

The executable is not signed: Windows SmartScreen may show "Windows protected your PC".
Click "More info", then "Run anyway". Each release also lists the SHA-256 sums of the
files, so you can check what you downloaded.

### Shortcuts

| Shortcut | Action |
|---|---|
| `Ctrl + Alt + H` | Show or hide the crosshair |
| `Ctrl + Alt + →` / `←` | Next / previous profile |
| `Ctrl + Alt + O` | Open the settings |

You can change them in **Options › Keyboard shortcuts**.

In the editor, when the settings window is active:

| Shortcut | Action |
|---|---|
| `Ctrl + click`, `Shift + click` | Select several layers |
| `Ctrl + A` | Select all layers |
| `Ctrl + D` | Duplicate the selection |
| `Del` | Delete the selection |
| `Ctrl + Z` / `Ctrl + Y` | Undo / redo |

## Switching crosshair automatically

| Situation | Where to set it |
|---|---|
| A different crosshair for each game | **Profiles › Linked games**: add the title of the game window, for example `VALORANT`. |
| Another crosshair while aiming | **Options › Aiming (right click)**: "Show another profile while right click is held". |
| One crosshair per weapon | **Options › Crosshair per weapon**: link a key to a profile. |

Mire only reads the title of the foreground window. For weapon keys, it only looks at the
keys you chose, and only when the game is in the foreground: so it does not know which
weapon you are really holding (mouse wheel, picked-up weapon, empty magazine).

At each change, the profile name is shown for one second below the crosshair. You can
turn this off in **Options › Profile name on screen**.

## Animating the crosshair with a key

In the **Editor**, choose an effect for a layer, then the trigger "Key held (keyboard)"
and the key: Ctrl to crouch, Space to jump, Shift to walk, or any other. The effect
plays as long as the key is down. Two examples are in the Library: "Jump: opens (Space)" and
"Crouch: tightens (Ctrl)".

Mire only looks at the keys used by your animations and your weapon keys.

### Several animations on one layer

The **+ Add an animation** button adds another one to the same layer (four at most),
each with its own effect and trigger. They play together: the cross can spread while
firing **and** change color during a jump. The examples "Red when firing" and
"Fire + jump" are in the Library.

The **Color change** effect takes the layer from its color to the one you choose, then
back. Like every effect in Mire, it reacts to your mouse and your keys: it never looks
at the game's picture.

## Crosshair codes

- **Mire code** (`MIRE1:…`): holds the whole profile, animations and images included.
  **Copy code** button in the Profiles page.
- **Valorant code** (`0;P;…`): paste it in the Library to import it. The **Copy as
  Valorant code** button does the opposite, when the crosshair can be drawn by Valorant
  (crosses and a dot of a single color, with no circle or image).
- **CS2 code** (`CS…`, or the older `CSGO-…` format): paste it in the Library to import
  it. The **Copy as CS2 code** button does the opposite, for a cross (full or T-shaped)
  and a dot of a single color (arms included). Sizes are adapted to the height of your
  screen. In CS2, paste the code in the crosshair settings (share and import button).

Animations go neither into Valorant nor into CS2: the code holds the crosshair at rest.
Riot and Valve do not document these formats: Mire relies on the community's work (for
CS2, the open-source library
[csgo-sharecode](https://github.com/akiver/csgo-sharecode)).

## Updates

Mire asks GitHub whether a newer version exists: shortly after it starts, then every six
hours, and when the settings open. This is its only Internet access, and it sends
nothing about you.

When a version is out, Mire tells you once with a message near the clock (never while a
game is in the foreground) and shows it in its icon's menu. In the settings, a button
appears with the list of changes: Mire downloads the version, checks its SHA-256 sum,
replaces `mire.exe` and restarts. After the update, the "What's new" window sums up what
changed.

You can turn this check off in **Options › Updates**.

## Language and colors

- **Options › Langue / Language**: French, English, or automatic (Mire follows the language of
  Windows).
- **Options › Colors**: the color swatches offered in the editor. Three palettes come
  on top of the usual one: red-green color blindness, blue-yellow color blindness and
  high contrast. Your existing crosshairs do not change.

## What Mire does not do

Mire draws a transparent window, always on top and click-through. It does not inject
itself into any process, uses no hook, does not read the games' memory and does not
change any game file. Mouse clicks and keys arrive through Raw Input, the standard
Windows API: only the keys you chose are taken into account.

> [!WARNING]
> Each game's rules remain your responsibility: check that crosshair overlays are
> allowed before playing competitively.

## Configuration

- If `mire_config.json` sits next to `mire.exe`, Mire uses it: this is the **portable
  mode**, handy on a USB stick.
- Otherwise, the configuration is in `%APPDATA%\Mire\mire_config.json`.

You switch from one mode to the other in **Options › Configuration file**.

### Backups

While you adjust your crosshairs, Mire regularly copies your configuration into the
`mire_backups` folder, next to the configuration file, and keeps the last 10 copies.
**Options › Backups** lists them with their date: one click restores the one you choose
(and `Ctrl + Z` undoes the restore if you change your mind).

## Driving Mire from Claude (MCP server)

`mire.exe --mcp` starts an MCP server: an AI such as Claude can then create and adjust
your crosshairs for you. To add it to Claude Code:

```powershell
claude mcp add mire -- "C:\path\to\mire.exe" --mcp
```

When the overlay is running, it is the one that writes the configuration file: the
server sends it the changes by message, and they show up right away.

Tools: `get_state`, `get_profile`, `list_presets`, `render`, `apply_preset`,
`update_layer`, `add_layer`, `remove_layer`, `move_layer`, `split_layer`,
`set_active_profile`, `update_profile`,
`import_code`, `update_options`, `set_visible`, `ui_screenshot`.

The server describes the settings of a layer by itself (shapes, glow, animations): the AI
discovers them by reading the list of tools. Its descriptions are in French.

## For developers

### Build

```powershell
cargo build --release
.\target\release\mire.exe
```

A single executable, several modes:

| Command | Role |
|---|---|
| `mire.exe` | Overlay, icon next to the clock and keyboard shortcuts |
| `mire.exe --settings` | Settings window (opened by the overlay) |
| `mire.exe --mcp` | MCP server on standard input / output |
| `mire.exe --after-update` | Restart after an update |

Tests: `cargo test`. Each push to GitHub runs them too (`.github/workflows/ci.yml`).

### Publishing a version

1. Change `version` in `Cargo.toml` (for example `1.5.0`).
2. Add a `## 1.5.0` section at the top of `CHANGELOG.md` and `CHANGELOG.en.md`, with the
   same number of lines in both languages, then commit.
3. Create and push the matching tag:

   ```powershell
   git tag v1.5.0
   git push origin v1.5.0
   ```

The `.github/workflows/release.yml` workflow builds Mire, runs the tests and publishes
the release with `mire.exe`, a zip archive and the SHA-256 sums. The automatic update
relies on these files. The release notes take the `CHANGELOG` section in both languages:
this is what Mire shows before installing the version, and in "What's new" afterwards.

### Translating

The interface texts are written in French in the code, wrapped in `t("…")` or
`tf("…{}…", …)`. Their English version is in `src/i18n_en.rs`. A test fails if a text
has no translation.

## License

No license: all rights reserved. You may download and use Mire, but not copy, modify or
redistribute its code without permission.
