# Avatar Plugin

[English](README.md) | **Deutsch** | [Русский](README_ru.md)

Das Plugin rendert einen einfachen Avatar in OBS. Es fängt Tastatur- und Mauseingaben ab und animiert den Avatar damit.

Zum Testen gibt es `examples`:

- `cargo run --release --package avatar-plugin --example wayland_keyboard_capture --features wayland`: prüft das Abfangen von Tasten.

> [!WARNING]
> Unter Wayland liest es direkt von den Eingabegeräten.

## Plugin-Einstellungen

### Avatar-Struktur

Der Avatar wird von `loader.rs` geladen.

```
bongo_cat/
├── face/
│   ├── config.json       # Konfiguration der Gesichtsausdrücke
│   ├── 0.png            # Neutrales Gesicht
│   ├── 1.png            # Fröhliches Gesicht
│   ├── 2.png            # Trauriges Gesicht
│   └── 3.png            # Überraschtes Gesicht
│
└── mode/
    ├── config.json       # Liste der verfügbaren Modi
    │
    ├── keyboard/         # Modus "Keyboard"
    │   ├── config.json
    │   ├── bg.png
    │   ├── catbg.png
    │   ├── keyboard/     # Tasten
    │   │   ├── 0.png
    │   │   ├── 1.png
    │   │   └── ...
    │   ├── lefthand/     # Linke Hand
    │   │   ├── leftup.png
    │   │   ├── 0.png
    │   │   └── ...
    │   └── righthand/    # Rechte Hand
    │       ├── rightup.png
    │       ├── 0.png
    │       └── ...
    │
    └── standard/         # Weitere Modi
        └── ...
```

## Ereignisse und Reaktionen

## Implementierung

### Deformation (moc3-Datei, Live2D Cubism)

Das Live2D Cubism SDK ist eine proprietäre Bibliothek; das Referenzprojekt nutzt sie, und es gibt keine Rust-Portierung.
`.moc3` ist eine kompilierte Modelldatei von Live2D Cubism 3. Ein Binärformat mit Mesh-Daten (Deformation), Parametern, Deformern und Modellteilen.
Das Referenzprojekt lädt sie über das SDK, reicht die Parameter (Eingaben) durch und rendert darüber.

> [!NOTE]
> Vorerst schreibe ich das für einfache PNGs.
> Physik und Deformation müssen noch ergänzt werden.

Eine dynamische Hand braucht *Rigid Deformation*. Nativ geht das mit `atan2` für den Drehwinkel und einer Skalierung des Befestigungspunkts am Avatar.

### Windows

- Windows Hooks API

### X11

- XInput2 und XRecord

### Wayland

Das Abfangen der Eingaben basiert auf evdev, also direktem Zugriff auf die Geräte.
Ein Umstieg auf udev und polkit ist geplant.

Derzeit werden alle Tastaturgeräte unter `/dev/input/event*` durchsucht und an den Tasten `A`, `Z` und `Enter` erkannt.
Tastendrücke werden per nicht blockierendem Polling verarbeitet. Für jedes Ereignis wird ein Callback aufgerufen.

> [!NOTE]
> Erhöhte Rechte nötig
> Zum Abfangen werden derzeit Rechte benötigt: `sudo usermod -a -G input $USER ; newgrp input`
> oder das Ausführen als root.

Es läuft in einem einzigen Thread mit nicht blockierender Ein-/Ausgabe. Auf jedem Deskriptor wird `O_NONBLOCK` gesetzt.
`InputCapture::poll` wird jeden Frame aus `video_tick` aufgerufen, fragt alle Geräte ab und ruft `device.fetch_events()` auf.

```rust
let fd = device.as_raw_fd();
let flags = libc::fcntl(fd, libc::F_GETFL);
libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK);
```

## Beispiele

- [wayland_keyboard_capture.rs](./examples/wayland_keyboard_capture.rs) - zeigt das Abfangen von Eingaben unter Wayland
- [avatar_render_keyboard.rs](./examples/avatar_render_keyboard.rs), [avatar_render_standard.rs](./examples/avatar_render_standard.rs) - zeigen das Rendern des Avatars mit Deformation und Animationen

## Referenzen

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

Nutzt das Live2D Cubism SDK, eine proprietäre Bibliothek (Alternativen: `cubism-rs`, `spine-rs`, `inochi2d`). OpenGL. Mesh-Deformation über Kontrollpunkte.
Mesh-Deformation wird benötigt.

```cpp
// Hook.cpp - nur Windows

void Hook::Start() {
    th = new std::thread(&Hook::Run, this);
    th->detach();  // ← Losgelöster Thread!
}

void Hook::Run() {
    // Hooks registrieren
    // Message Loop
    while ((bRet = GetMessage(&msg, 0, 0, 0)) != 0) {
        if (isExist) break;  // einfaches Flag
        DispatchMessage(&msg);
    }
}

// Der Callback wird aus der Windows Message Loop aufgerufen
LRESULT Hook::KeyboardHookProc(...) {
    eventManager->KeyEventDown(key);  // Zustand aktualisieren
    return CallNextHookEx(...);
}
```

1. **Losgelöster Thread** - kein join nötig
2. **Message Loop** - endet von selbst
3. **Einfacher Zustand** - ein bool-Array für die Tasten
4. **Polling aus dem Modell** - `GetKeySignal(key)`

## Lizenz

GPL-3.0 (wie in rust-obs-plugins verwendet)
