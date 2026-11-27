# Bongo Cat Avatar Configuration

**English** | [Deutsch](README_de.md) | [Русский](README_ru.md)

## Configuration

### avatar.json

Main configuration file: describes the whole avatar and is the input for the OBS plugin:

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

**Main sections:**

- `settings` - general settings
- `faces` - facial expression configuration
- `modes` - list and settings of the modes
- `keybindings` - key bindings
- `animation` - animation parameters
- `rendering` - rendering settings
- `audio` - audio reactivity settings

### face/config.json

Binds hotkeys to facial expressions:

```json
{
  "HotKey": ["f1", "f2", "f3", "f4"],
  "FaceImageName": ["0.png", "1.png", "2.png", "3.png"]
}
```

**Fields:**

- `HotKey` - keys that switch the expression
- `FaceImageName` - the matching images

**Expressions:**

- F1 (0.png) - Neutral
- F2 (1.png) - Happy
- F3 (2.png) - Sad
- F4 (3.png) - Surprised

### mode/config.json

List of available modes:

```json
{
  "ModelPath": ["standard", "keyboard", "feixue", "bilibiliduo", "mania"]
}
```

**Fields:**

- `ModelPath` - folder names of the modes

### mode/{mode_name}/config.json

Configuration of a single mode (for example `keyboard`):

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

**Sections:**

#### Backgrounds

- `BackgroundImageName` - main background
- `CatBackgroundImageName` - background with the cat

#### Live2D model (optional)

- `HasModel` - whether to use a Live2D model
- `CatModelPath` - path to the model

#### Keys

- `KeysImagePath` - folder with the key images
- `KeysImageName` - list of image files
- `KeyUse` - keyboard keys they are bound to

#### Left hand

- `ModelHasLeftHandModel` - whether to use Live2D (usually false)
- `LeftHandImagePath` - folder with the animation
- `LeftHandUpImageName` - hand in the raised position
- `LeftHandImageName` - frames of the key-press animation

#### Right hand

- `ModelHasRightHandModel` - whether to use Live2D
- `RightHandImagePath` - folder with the animation
- `RightHandUpImageName` - hand in the raised position
- `RightHandImageName` - frames of the key-press animation

## 🎮 Key bindings

> [!NOTE]
> Expressions switch with the keys from `face/config.json` (F1–F4) and also with the number
> keys 1–4; 0 or Escape clears the face. Switching modes with keys 1–5 is not implemented in
> the plugin yet.

### Facial expressions

| Key | Expression | File  |
| --- | ---------- | ----- |
| F1  | Neutral    | 0.png |
| F2  | Happy      | 1.png |
| F3  | Sad        | 2.png |
| F4  | Surprised  | 3.png |

### Switching modes

| Key | Mode         |
| --- | ------------ |
| 1   | Keyboard     |
| 2   | Standard     |
| 3   | Feixue       |
| 4   | Bilibili Duo |
| 5   | Mania        |

### Actions in Keyboard mode

| Key    | Action      | Image          |
| ------ | ----------- | -------------- |
| lctrl  | Key 0       | keyboard/0.png |
| lshift | Key 1       | keyboard/1.png |
| r      | Key 2       | keyboard/2.png |
| down   | Arrow down  | keyboard/3.png |
| right  | Arrow right | keyboard/4.png |
| left   | Arrow left  | keyboard/5.png |
| up     | Arrow up    | keyboard/6.png |

## 🎨 Creating your own configurations

### Adding a facial expression

1. Create a PNG file (for example `4.png`)
2. Put it into `face/`
3. Update `face/config.json`:

```json
{
  "HotKey": ["f1", "f2", "f3", "f4", "f5"],
  "FaceImageName": ["0.png", "1.png", "2.png", "3.png", "4.png"]
}
```

### Creating a mode

1. Create the folder `mode/my_mode/`
2. Add the required assets:
   - `bg.png` - background
   - `catbg.png` - background with the cat
   - `lefthand/` - folder with the animation
   - `righthand/` - folder with the animation
3. Create `config.json`:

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

4. Add it to `mode/config.json`:

```json
{
  "ModelPath": [
    "standard",
    "keyboard",
    "my_mode" // ← new mode
  ]
}
```

## 📐 Image requirements

### General

- **Format**: PNG with an alpha channel
- **Color mode**: RGBA
- **Transparency**: required for correct layering

### Recommended sizes

#### Backgrounds

- `bg.png`: 1280x768 or larger
- `catbg.png`: 1280x768 or larger

#### Facial expressions

- Size: ~400x400px
- Position: centered on the cat's head

#### Hands

- Size: ~300x400px
- Pivot: at the base (shoulder)

#### Keys

- Size: ~150x150px
- Transparent background required

## 🔧 Using it in code

### Loading through the loader

```rust
use crate::loader::Avatar;
use std::path::Path;

// Load the avatar
let avatar = Avatar::load_from_file(Path::new("./assets/bongo_cat"))?;
// or with the settings from avatar.json:
// let avatar = Avatar::load_from_config(Path::new("./assets/bongo_cat/avatar.json"))?;

// Get a mode
let keyboard = avatar.get_mode("keyboard").unwrap();

// Get an expression
let happy_face = avatar.get_face_by_key("f2").unwrap();
```

### Handling events

```rust
// F2 pressed - switch to the happy face
if key == "f2" {
    if let Some(face) = avatar.get_face_by_key("f2") {
        // Display face.data
    }
}

// Key pressed - animation
if let Some(mode) = avatar.get_mode("keyboard") {
    if let Some(key_img) = mode.key_images.get("lctrl") {
        // Show the key press
    }
}
```

## 📝 Notes

- All paths in the configs are relative to the avatar folder
- The order of array elements matters (the indices correspond to each other)
- Live2D models are optional; plain PNGs work too
- Use optimized PNGs for better performance

## 🔗 Related

- [loader.rs](../../src/loader.rs) - loader API
- [avatar.json](avatar.json) - main configuration
- Reference: [Bongobs Cat Plugin](https://github.com/a1928370421/Bongobs-Cat-Plugin)
