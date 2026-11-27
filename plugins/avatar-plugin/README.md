# Avatar Plugin

**English** | [Deutsch](README_de.md) | [Русский](README_ru.md)

The plugin renders a simple avatar in OBS. It captures keyboard and mouse input and animates the avatar from it.

There are `examples` for testing:

- `cargo run --release --package avatar-plugin --example wayland_keyboard_capture --features wayland`: checks key capture.

> [!WARNING]
> On Wayland it reads directly from the input devices.

## Plugin Settings

### Avatar Structure

The avatar is loaded by `loader.rs`.

```
bongo_cat/
├── face/
│   ├── config.json       # Facial expression configuration
│   ├── 0.png            # Neutral face
│   ├── 1.png            # Happy face
│   ├── 2.png            # Sad face
│   └── 3.png            # Surprised face
│
└── mode/
    ├── config.json       # List of available modes
    │
    ├── keyboard/         # "Keyboard" mode
    │   ├── config.json
    │   ├── bg.png
    │   ├── catbg.png
    │   ├── keyboard/     # Keys
    │   │   ├── 0.png
    │   │   ├── 1.png
    │   │   └── ...
    │   ├── lefthand/     # Left hand
    │   │   ├── leftup.png
    │   │   ├── 0.png
    │   │   └── ...
    │   └── righthand/    # Right hand
    │       ├── rightup.png
    │       ├── 0.png
    │       └── ...
    │
    └── standard/         # Other modes
        └── ...
```

## Events and Reactions

## Implementation

### Deformation (moc3 file, Live2D Cubism)

The Live2D Cubism SDK is a proprietary library; the reference project uses it, and there is no Rust port.
`.moc3` is a compiled Live2D Cubism 3 model file. It is a binary format containing mesh data (deformation), parameters, deformers and model parts.
The reference project loads it through the SDK, passes the parameters (input) in and renders through it.

> [!NOTE]
> For now I am writing this for plain PNGs.
> Physics and deformation still need to be added.

A dynamic hand needs *rigid deformation*. Natively this can be done with `atan2` to compute the rotation angle, plus scaling of the attachment point on the avatar.

### Windows

- Windows Hooks API

### X11

- XInput2 and XRecord

### Wayland

Input capture is based on evdev, i.e. direct access to the devices.
A move to udev and polkit is planned.

It currently scans all keyboard devices in `/dev/input/event*` and identifies them by the keys `A`, `Z` and `Enter`.
Key presses are handled with non-blocking polling. A callback is called for every event.

> [!NOTE]
> Elevated privileges required
> Capturing currently needs permissions: `sudo usermod -a -G input $USER ; newgrp input`
> or running as root.

It runs in a single thread with non-blocking I/O. `O_NONBLOCK` is set on every descriptor.
`InputCapture::poll` is called every frame from `video_tick`, polls all devices and calls `device.fetch_events()`.

```rust
let fd = device.as_raw_fd();
let flags = libc::fcntl(fd, libc::F_GETFL);
libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK);
```

## Examples

- [wayland_keyboard_capture.rs](./examples/wayland_keyboard_capture.rs) - demonstrates input capture under Wayland
- [avatar_render_keyboard.rs](./examples/avatar_render_keyboard.rs), [avatar_render_standard.rs](./examples/avatar_render_standard.rs) - demonstrate rendering the avatar with deformation and animations

## References

- [Input capture; MacOS, Windows, x11 / rdev](https://github.com/Narsil/rdev)
- [Input capture; MacOS, Windows, x11 / device_query](https://github.com/ostrosco/device_query)
- [Bongo.cat](https://github.com/Externalizable/bongo.cat/blob/master)
- [Bongobs-Cat-Plugin](https://github.com/a1928370421/Bongobs-Cat-Plugin)
- [evdev documentation](https://docs.rs/evdev/)
- [bevy_spritesheet_animation](https://docs.rs/bevy_spritesheet_animation/)
- [skeletal_animation](https://github.com/PistonDevelopers/skeletal_animation)
- [BongoCat / Desktop App - Tauri and Live2D.js](https://github.com/ayangweb/BongoCat/tree/master)
- [Awesome Bongo Cats](https://github.com/g0l4/BongoCat-Models)
- [wayland bongocat widget](https://github.com/saatvik333/wayland-bongocat)

## Bongobs-Cat-Plugin

Uses the Live2D Cubism SDK, a proprietary library (alternatives: `cubism-rs`, `spine-rs`, `inochi2d`). OpenGL. Mesh deformation through control points.
Mesh deformation is needed.

```cpp
// Hook.cpp - Windows only

void Hook::Start() {
    th = new std::thread(&Hook::Run, this);
    th->detach();  // ← Detached thread!
}

void Hook::Run() {
    // Register hooks
    // Message loop
    while ((bRet = GetMessage(&msg, 0, 0, 0)) != 0) {
        if (isExist) break;  // simple flag
        DispatchMessage(&msg);
    }
}

// The callback is called from the Windows message loop
LRESULT Hook::KeyboardHookProc(...) {
    eventManager->KeyEventDown(key);  // update state
    return CallNextHookEx(...);
}
```

1. **Detached thread** - no join needed
2. **Message loop** - ends naturally
3. **Simple state** - a bool array for the keys
4. **Polling from the model** - `GetKeySignal(key)`

## License

GPL-3.0 (as used in rust-obs-plugins)
