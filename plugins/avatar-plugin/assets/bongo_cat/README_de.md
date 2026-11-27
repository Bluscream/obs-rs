# Bongo Cat Avatar Configuration

[English](README.md) | **Deutsch** | [Русский](README_ru.md)

## Konfiguration

### avatar.json

Haupt-Konfigurationsdatei: beschreibt den ganzen Avatar und ist die Eingabe für das OBS-Plugin:

```json
{
  "avatar": {
    "name": "Bongo Cat",
    "version": "1.0.0",
    "settings": {
      "default_mode": "keyboard",
      "canvas_width": 1280,
      "canvas_height": 768
    },
    "faces": { ... },
    "modes": { ... },
    "keybindings": { ... },
    "animation": { ... }
  }
}
```

**Hauptabschnitte:**

- `settings` - allgemeine Einstellungen
- `faces` - Konfiguration der Gesichtsausdrücke
- `modes` - Liste und Einstellungen der Modi
- `keybindings` - Tastenbelegung
- `animation` - Animationsparameter
- `rendering` - Render-Einstellungen
- `audio` - Einstellungen für die Audio-Reaktion

### face/config.json

Belegt Hotkeys mit Gesichtsausdrücken:

```json
{
  "HotKey": ["f1", "f2", "f3", "f4"],
  "FaceImageName": ["0.png", "1.png", "2.png", "3.png"]
}
```

**Felder:**

- `HotKey` - Tasten, die den Ausdruck wechseln
- `FaceImageName` - die zugehörigen Bilder

**Ausdrücke:**

- F1 (0.png) - Neutral
- F2 (1.png) - Fröhlich
- F3 (2.png) - Traurig
- F4 (3.png) - Überrascht

### mode/config.json

Liste der verfügbaren Modi:

```json
{
  "ModelPath": ["standard", "keyboard", "feixue", "bilibiliduo", "mania"]
}
```

**Felder:**

- `ModelPath` - Ordnernamen der Modi

### mode/{mode_name}/config.json

Konfiguration eines einzelnen Modus (zum Beispiel `keyboard`):

```json
{
  "BackgroundImageName": "bg.png",
  "CatBackgroundImageName": "catbg.png",

  "HasModel": true,
  "CatModelPath": "model/cat",

  "KeysImagePath": "keyboard",
  "KeysImageName": ["0.png", "1.png", "2.png", ...],
  "KeyUse": ["lctrl", "lshift", "r", "down", "right", "left", "up"],

  "ModelHasLeftHandModel": false,
  "LeftHandImagePath": "lefthand",
  "LeftHandUpImageName": "leftup.png",
  "LeftHandImageName": ["0.png", "1.png", "2.png"],

  "ModelHasRightHandModel": false,
  "RightHandImagePath": "righthand",
  "RightHandUpImageName": "rightup.png",
  "RightHandImageName": ["0.png", "1.png", "2.png", "3.png"]
}
```

**Abschnitte:**

#### Hintergründe

- `BackgroundImageName` - Haupthintergrund
- `CatBackgroundImageName` - Hintergrund mit der Katze

#### Live2D-Modell (optional)

- `HasModel` - ob ein Live2D-Modell verwendet wird
- `CatModelPath` - Pfad zum Modell

#### Tasten

- `KeysImagePath` - Ordner mit den Tastenbildern
- `KeysImageName` - Liste der Bilddateien
- `KeyUse` - zugeordnete Tastaturtasten

#### Linke Hand

- `ModelHasLeftHandModel` - ob Live2D verwendet wird (meist false)
- `LeftHandImagePath` - Ordner mit der Animation
- `LeftHandUpImageName` - Hand in angehobener Stellung
- `LeftHandImageName` - Frames der Tastendruck-Animation

#### Rechte Hand

- `ModelHasRightHandModel` - ob Live2D verwendet wird
- `RightHandImagePath` - Ordner mit der Animation
- `RightHandUpImageName` - Hand in angehobener Stellung
- `RightHandImageName` - Frames der Tastendruck-Animation

## 🎮 Tastenbelegung

> [!NOTE]
> Die Ausdrücke wechseln mit den Tasten aus `face/config.json` (F1–F4) und zusätzlich mit den
> Zifferntasten 1–4; 0 oder Escape setzt das Gesicht zurück. Moduswechsel per Taste 1–5 ist im
> Plugin noch nicht umgesetzt.

### Gesichtsausdrücke

| Taste | Ausdruck   | Datei |
| ----- | ---------- | ----- |
| F1    | Neutral    | 0.png |
| F2    | Fröhlich   | 1.png |
| F3    | Traurig    | 2.png |
| F4    | Überrascht | 3.png |

### Moduswechsel

| Taste | Modus        |
| ----- | ------------ |
| 1     | Keyboard     |
| 2     | Standard     |
| 3     | Feixue       |
| 4     | Bilibili Duo |
| 5     | Mania        |

### Aktionen im Keyboard-Modus

| Taste  | Aktion        | Bild           |
| ------ | ------------- | -------------- |
| lctrl  | Taste 0       | keyboard/0.png |
| lshift | Taste 1       | keyboard/1.png |
| r      | Taste 2       | keyboard/2.png |
| down   | Pfeil runter  | keyboard/3.png |
| right  | Pfeil rechts  | keyboard/4.png |
| left   | Pfeil links   | keyboard/5.png |
| up     | Pfeil hoch    | keyboard/6.png |

## 🎨 Eigene Konfigurationen erstellen

### Gesichtsausdruck hinzufügen

1. Eine PNG-Datei anlegen (zum Beispiel `4.png`)
2. In `face/` ablegen
3. `face/config.json` anpassen:

```json
{
  "HotKey": ["f1", "f2", "f3", "f4", "f5"],
  "FaceImageName": ["0.png", "1.png", "2.png", "3.png", "4.png"]
}
```

### Neuen Modus anlegen

1. Den Ordner `mode/my_mode/` anlegen
2. Die nötigen Ressourcen hinzufügen:
   - `bg.png` - Hintergrund
   - `catbg.png` - Hintergrund mit der Katze
   - `lefthand/` - Ordner mit der Animation
   - `righthand/` - Ordner mit der Animation
3. `config.json` anlegen:

```json
{
  "BackgroundImageName": "bg.png",
  "CatBackgroundImageName": "catbg.png",
  "HasModel": false,
  "LeftHandImagePath": "lefthand",
  "LeftHandUpImageName": "leftup.png",
  "LeftHandImageName": ["0.png", "1.png"],
  "RightHandImagePath": "righthand",
  "RightHandUpImageName": "rightup.png",
  "RightHandImageName": ["0.png", "1.png"]
}
```

4. In `mode/config.json` eintragen:

```json
{
  "ModelPath": [
    "standard",
    "keyboard",
    "my_mode" // ← neuer Modus
  ]
}
```

## 📐 Anforderungen an die Bilder

### Allgemein

- **Format**: PNG mit Alphakanal
- **Farbmodus**: RGBA
- **Transparenz**: nötig für korrektes Überlagern

### Empfohlene Größen

#### Hintergründe

- `bg.png`: 1280x768 oder größer
- `catbg.png`: 1280x768 oder größer

#### Gesichtsausdrücke

- Größe: ~400x400px
- Position: mittig auf dem Kopf der Katze

#### Hände

- Größe: ~300x400px
- Drehpunkt: am Ansatz (Schulter)

#### Tasten

- Größe: ~150x150px
- Transparenter Hintergrund erforderlich

## 🔧 Verwendung im Code

### Laden über den Loader

```rust
use crate::loader::Avatar;
use std::path::Path;

// Avatar laden
let avatar = Avatar::load_from_file(Path::new("./assets/bongo_cat"))?;
// oder mit den Einstellungen aus avatar.json:
// let avatar = Avatar::load_from_config(Path::new("./assets/bongo_cat/avatar.json"))?;

// Modus holen
let keyboard = avatar.get_mode("keyboard").unwrap();

// Ausdruck holen
let happy_face = avatar.get_face_by_key("f2").unwrap();
```

### Ereignisse verarbeiten

```rust
// F2 gedrückt - auf das fröhliche Gesicht wechseln
if key == "f2" {
    if let Some(face) = avatar.get_face_by_key("f2") {
        // face.data anzeigen
    }
}

// Taste gedrückt - Animation
if let Some(mode) = avatar.get_mode("keyboard") {
    if let Some(key_img) = mode.key_images.get("lctrl") {
        // Tastendruck anzeigen
    }
}
```

## 📝 Hinweise

- Alle Pfade in den Konfigurationen sind relativ zum Avatar-Ordner
- Die Reihenfolge der Array-Elemente ist wichtig (die Indizes gehören zusammen)
- Live2D-Modelle sind optional; reine PNGs funktionieren auch
- Für bessere Performance optimierte PNGs verwenden

## 🔗 Verwandt

- [loader.rs](../../src/loader.rs) - Loader-API
- [avatar.json](avatar.json) - Haupt-Konfiguration
- Referenz: [Bongobs Cat Plugin](https://github.com/a1928370421/Bongobs-Cat-Plugin)
