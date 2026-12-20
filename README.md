<h1 align="center">SaveManager&nbsp;VI</h1>

<p align="center">
  <b>Switch saves in one click. Never lose anything.</b><br>
  Save manager for the GTA&nbsp;6 port · Windows · a single <code>.exe</code>
</p>

<p align="center">
  🇬🇧 English · 🇫🇷 Français · 🇪🇸 Español · 🇩🇪 Deutsch · 🇮🇹 Italiano · 🇵🇹 Português · 🇷🇺 Русский
</p>

---

## Why

You have several saves ("Jason", "Jordanne", "100%", "Cheated Save"…) but the game only reads one at a time. SaveManager keeps each save in a `.zip`, loads the one you pick and **keeps the previous one safe**: nothing is ever deleted or overwritten.

## How it works

1. **On first launch**, point it at the save folder the game reads (for example `…\7952987A\saves`). SaveManager tries to find it on its own.
2. A **`SaveManager`** folder is created **next to** that folder, with just two sub-folders:

```
7952987A\
├─ saves\            ← the folder the game reads (the active save)
└─ SaveManager\
   ├─ Saves\         ← one save = one .zip, always its latest version
   └─ Current\       ← the waiting room: old versions and replaced saves
```

3. **Load** a save: the current one is secured first, then the new one is extracted and verified before it takes its place.
4. **Archive** the current save: it is zipped under the **name of the active save**.

### The active save, detected by its content

SaveManager compares the real content (a SHA-256 fingerprint of every file) of your game folder with your zips. Even if you copy a save by hand, it recognizes it.

| What it sees | What it shows | What happens when you archive |
|---|---|---|
| Identical to a zip in `Saves` | **ACTIVE** | Nothing to archive |
| Identical to an old version | **OLD VERSION** | Nothing to archive |
| A known save, played since | **MODIFIED** | The zip with the same name is updated, the old one goes to `Current` |
| Matches nothing | **UNKNOWN** | New zip named after its date (`Save 2026-12-20 00-51-19`), can be renamed afterwards |

Example: you rename a save "100%" and load it. You play, then archive: it is saved as "100%". You load "Jason": "Jason" becomes the active save.

### Zips made from anywhere

You (or other players) can zip a save from any level, SaveManager finds the `saves` content on its own:

| Zip made from | Works |
|---|---|
| the content of `saves` | ✅ |
| the `saves` folder | ✅ |
| the `7952987A` folder | ✅ only what is inside `saves` is used (`menu_style.ini`, `storage\`… are left out) |
| `Data`, or the game root | ✅ same |

Both `/` and `\` paths, upper/lower case, macOS junk (`__MACOSX`, `.DS_Store`) and unsafe paths (`..`, absolute, `C:`) are handled. A zip that is empty, damaged, truncated, password-protected or not a zip is refused before anything is touched. The original zip is never modified.

## Data safety

**Rule number one: SaveManager never deletes a save.**

- A replaced save is **moved** to `Current`, never overwritten.
- Every zip is **verified** (CRC + content fingerprint) before and after use; a damaged zip is refused and nothing is changed.
- Loading is done in two stages: extraction to a temporary folder, verification, then the swap. If anything fails, the previous state is **put back**.
- **One action at a time.** If you click something else while an operation is running, the app tells you which one is in progress. A thin bar at the top shows its progress.
- Closing the window during an operation waits for it to finish cleanly.
- A second instance of the app is refused (lock) to avoid conflicts.
- An obviously wrong game folder (more than 10,000 files or 4 GB) is refused.
- The only files the app deletes are its own temporary ones (`*.part`, empty `.staging-*`).
- If the game is open (locked files), switching is refused.

## Usage

| Action | Effect |
|---|---|
| **Load** | Replaces the game's save with this one |
| **Archive current save** | Zips the game's save into `Saves` |
| **Add a .zip** | Copies an external zip into `Saves` (never overwrites) |
| **Rename** | Renames a zip in `Saves` (never overwrites) |
| **Saves / Current** | Opens the folder in Explorer |
| **Settings** | Language, interface scale, save folder |

> Close the game before switching saves.

## Build

Requirements: [Rust](https://rustup.rs) ≥ 1.88 (edition 2024), Windows.

```bat
build.bat            :: builds and copies SaveManager.exe next to the .bat
build.bat test       :: runs the tests first
```

Or by hand: `cargo build --release` → `target\release\SaveManager.exe`.

Settings are stored in `SaveManager.json`, next to the exe.

### Tests

```bat
cargo test
```

The tests cover edge cases: unknown saves, hand-copied saves, corrupted zips, a second instance, failures in the middle of a swap, renames, and a check that no save fingerprint is lost after many switches.
To try it on a copy of your real saves: `set SAVEMANAGER_REAL_SAVE=D:\path\to\saves` then `cargo test --test real_data -- --ignored`.

## Tech

Rust · [`eframe`/`egui`](https://github.com/emilk/egui) · `zip` · `sha2` · Anton, Barlow, Fira Sans and Oswald fonts (SIL OFL).

## License

To be defined by the repository owner. Unofficial project, not affiliated with Rockstar Games or Take-Two.
