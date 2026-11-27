/// Represents different types of input events
#[derive(Debug, Clone, PartialEq)]
#[allow(dead_code)] // public API; not all variants are constructed in every example/build
pub enum InputEvent {
    /// Key press event with key code
    KeyPress(u32),
    /// Key release event with key code
    KeyRelease(u32),
    /// Mouse move event with delta values (x, y)
    MouseMove(i32, i32),
    /// Mouse button press event with button code
    MouseButtonPress(u32),
    /// Mouse button release event with button code
    MouseButtonRelease(u32),
    /// Mouse scroll event with delta values (horizontal, vertical)
    MouseScroll(i32, i32),
}

/// Error type for input capture operations
#[derive(Debug, thiserror::Error)]
#[allow(dead_code)] // public API; not all variants are constructed in every example/build
pub enum InputCaptureError {
    #[error("Failed to initialize input capture: {0}")]
    InitError(String),
    #[error("Failed to poll events: {0}")]
    PollError(String),
    #[error("Platform not supported")]
    UnsupportedPlatform,
}

/// Main struct for capturing input events
pub struct InputCapture {
    #[cfg(target_os = "windows")]
    inner: windows::WindowsInputCapture,

    // Cargo features are additive: with both enabled (`--all-features`),
    // Wayland wins and the X11 backend is left out.
    #[cfg(all(target_os = "linux", feature = "x11", not(feature = "wayland")))]
    inner: x11::X11InputCapture,

    #[cfg(all(target_os = "linux", feature = "wayland"))]
    inner: wayland::WaylandInputCapture,

    #[cfg(not(any(
        target_os = "windows",
        all(target_os = "linux", feature = "x11"),
        all(target_os = "linux", feature = "wayland")
    )))]
    inner: unsupported::UnsupportedInputCapture,
}

impl InputCapture {
    /// Creates a new `InputCapture` instance
    ///
    /// # Errors
    ///
    /// Returns [`InputCaptureError::InitError`] if the platform backend cannot be initialised.
    pub fn new() -> Result<Self, InputCaptureError> {
        #[cfg(target_os = "windows")]
        let inner = windows::WindowsInputCapture::new()?;

        #[cfg(all(target_os = "linux", feature = "x11", not(feature = "wayland")))]
        let inner = x11::X11InputCapture::new()?;

        #[cfg(all(target_os = "linux", feature = "wayland"))]
        let inner = wayland::WaylandInputCapture::new()?;

        #[cfg(not(any(
            target_os = "windows",
            all(target_os = "linux", feature = "x11"),
            all(target_os = "linux", feature = "wayland")
        )))]
        let inner = unsupported::UnsupportedInputCapture::new()?;

        Ok(Self { inner })
    }

    /// Polls for new input events.
    /// This method should be called periodically (e.g. in `video_tick`).
    /// Returns a list of events that occurred since the last poll.
    pub fn poll(&mut self) -> Vec<InputEvent> {
        self.inner.poll()
    }
}

// Platform-specific implementations

#[cfg(target_os = "windows")]
mod windows {
    use super::*;

    pub struct WindowsInputCapture {
        // TODO: Add Windows-specific fields
    }

    impl WindowsInputCapture {
        pub fn new() -> Result<Self, InputCaptureError> {
            Ok(Self {})
        }

        pub fn poll(&mut self) -> Vec<InputEvent> {
            // TODO: Implement Windows polling (e.g. GetAsyncKeyState or message loop check)
            Vec::new()
        }
    }
}

#[cfg(all(target_os = "linux", feature = "x11", not(feature = "wayland")))]
mod x11 {
    use super::*;

    pub struct X11InputCapture {
        // TODO: Add X11-specific fields
    }

    impl X11InputCapture {
        pub fn new() -> Result<Self, InputCaptureError> {
            Ok(Self {})
        }

        pub fn poll(&mut self) -> Vec<InputEvent> {
            // TODO: Implement X11 polling (XPending + XNextEvent)
            Vec::new()
        }
    }
}

#[cfg(all(target_os = "linux", feature = "wayland"))]
mod wayland {
    use super::{InputCaptureError, InputEvent};
    use evdev::{Device, EventType, KeyCode};
    use std::os::unix::io::AsRawFd;

    pub struct WaylandInputCapture {
        devices: Vec<Device>,
    }

    impl WaylandInputCapture {
        pub fn new() -> Result<Self, InputCaptureError> {
            // check access to /dev/input
            let input_dir = std::path::Path::new("/dev/input");
            if !input_dir.exists() {
                return Err(InputCaptureError::InitError(
                    "Directory /dev/input does not exist".to_string(),
                ));
            }

            let mut keyboards = Vec::new();

            // Scan event* files
            if let Ok(entries) = std::fs::read_dir(input_dir) {
                for entry in entries.flatten() {
                    let path = entry.path();
                    if let Some(fname) = path.file_name().and_then(|n| n.to_str())
                        && fname.starts_with("event")
                        && let Ok(device) = Device::open(&path)
                        && is_keyboard(&device)
                    {
                        println!(
                            "Found keyboard: {} ({})",
                            device.name().unwrap_or("Unknown"),
                            path.display()
                        );
                        keyboards.push(path);
                    }
                }
            }

            if keyboards.is_empty() {
                println!("Warning: No keyboard devices found in /dev/input/");
            } else {
                println!("Found {} keyboard device(s)", keyboards.len());
            }

            let mut devices = Vec::new();
            for path in keyboards {
                match Device::open(&path) {
                    Ok(device) => {
                        // Set NON-BLOCKING mode
                        let fd = device.as_raw_fd();
                        // SAFETY: `fd` belongs to `device`, which is open for
                        // the duration of both calls.
                        unsafe {
                            let flags = libc::fcntl(fd, libc::F_GETFL);
                            if flags >= 0 {
                                libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK);
                            }
                        }

                        println!("Opened device (non-blocking): {}", path.display());
                        devices.push(device);
                    }
                    Err(e) => {
                        eprintln!("Failed to open device {}: {}", path.display(), e);
                    }
                }
            }

            Ok(Self { devices })
        }

        pub fn poll(&mut self) -> Vec<InputEvent> {
            let mut events = Vec::new();

            for device in &mut self.devices {
                // fetch_events is non-blocking (due to O_NONBLOCK flag)
                match device.fetch_events() {
                    Ok(iterator) => {
                        for ev in iterator {
                            // In evdev 0.13, event_type() returns EventType
                            // We need to check if it's a key event
                            if ev.event_type() == EventType::KEY {
                                // For key events, the code is the key code
                                let key_code = ev.code();
                                let event = match ev.value() {
                                    1 => Some(InputEvent::KeyPress(u32::from(key_code))),
                                    0 => Some(InputEvent::KeyRelease(u32::from(key_code))),
                                    _ => None, // Ignore repeat events (value=2)
                                };

                                if let Some(e) = event {
                                    events.push(e);
                                }
                            }
                        }
                    }
                    Err(_e) => {}
                }
            }

            events
        }
    }

    fn is_keyboard(device: &Device) -> bool {
        // Check for presence of keys A, Z and ENTER
        device.supported_keys().is_some_and(|keys| {
            keys.contains(KeyCode::KEY_A)
                && keys.contains(KeyCode::KEY_Z)
                && keys.contains(KeyCode::KEY_ENTER)
        })
    }
}

#[cfg(not(any(
    target_os = "windows",
    all(target_os = "linux", feature = "x11"),
    all(target_os = "linux", feature = "wayland")
)))]
mod unsupported {
    use super::*;

    pub struct UnsupportedInputCapture;

    impl UnsupportedInputCapture {
        pub fn new() -> Result<Self, InputCaptureError> {
            Err(InputCaptureError::UnsupportedPlatform)
        }

        pub fn poll(&mut self) -> Vec<InputEvent> {
            Vec::new()
        }
    }
}
