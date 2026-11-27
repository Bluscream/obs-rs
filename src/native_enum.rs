/// The error returned when an integer cannot be matched to any variant
/// of an `obs-rs` enum mirror.
///
/// Produced by the `from_raw` helper that the [`native_enum!`](crate::native_enum!) macro
/// generates for each enum.
#[derive(Debug)]
pub struct NativeParsingError {
    struct_name: &'static str,
    value: i64,
}

impl NativeParsingError {
    pub(crate) fn new(struct_name: &'static str, value: i64) -> Self {
        Self { struct_name, value }
    }
}

impl std::fmt::Display for NativeParsingError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "Failed to convert native value {} into {}",
            self.value, self.struct_name
        )
    }
}

impl std::error::Error for NativeParsingError {}

impl From<NativeParsingError> for crate::Error {
    fn from(err: NativeParsingError) -> Self {
        crate::Error::EnumOutOfRange(err.struct_name, err.value)
    }
}

/// Defines a Rust enum that mirrors a libobs C enum, with conversions
/// to and from the underlying integer representation.
///
/// The macro expands to:
///
/// * The Rust enum itself, deriving `Debug`, `Clone`, `Copy`, `Eq`, and
///   `PartialEq`.
/// * Inherent `as_raw` and `from_raw` methods for explicit conversion to
///   and from the C enum's integer type. `from_raw` returns a
///   `Result<Self, NativeParsingError>`.
/// * `From<Self>` and `TryFrom<i32>` impls for use with the standard
///   conversion traits.
///
/// Variants that only exist in some libobs versions go in trailing
/// `#[cfg(...)] { ... }` groups after the main body; the `cfg` is applied to
/// the variants and to their arms in `as_raw` / `from_raw`, so the native
/// constants are only referenced when the bindings have them:
///
/// ```ignore
/// native_enum!(Event, obs_frontend_event {
///     Exit => OBS_FRONTEND_EVENT_EXIT,
/// } #[cfg(obs_33_or_later)] {
///     ReplayBufferSaving => OBS_FRONTEND_EVENT_REPLAY_BUFFER_SAVING,
/// });
/// ```
///
/// Used internally; plugin code typically only sees the resulting enum.
#[macro_export]
macro_rules! native_enum {
    (
        $(#[$($attrs_enum:tt)*])* $name:ident,$native_name:ident {
            $($(#[$($attrss:tt)*])* $rust:ident => $native:ident,)*
        }
        $(#[cfg($cfg:meta)] {
            $($(#[$($cfg_attrss:tt)*])* $cfg_rust:ident => $cfg_native:ident,)*
        })*
    ) => {
        paste::item! {
            $(#[$($attrs_enum)*])*
            #[derive(Debug, Clone, Copy, Eq, PartialEq)]
            pub enum $name {
                $(
                    $(#[$($attrss)*])*
                    $rust,
                )*
                $($(
                    #[cfg($cfg)]
                    $(#[$($cfg_attrss)*])*
                    $cfg_rust,
                )*)*
            }

            impl $name {
                pub fn as_raw(&self) -> $native_name {
                    match self {
                        $(Self::$rust => [<$native_name _ $native>],)*
                        $($(#[cfg($cfg)] Self::$cfg_rust => [<$native_name _ $cfg_native>],)*)*
                    }
                }

                /// Converts a native value into the matching variant.
                ///
                /// # Errors
                ///
                /// Returns a [`NativeParsingError`](crate::NativeParsingError) if `value` matches no variant.
                #[allow(non_upper_case_globals)]
                pub fn from_raw(value: $native_name) -> Result<Self, $crate::native_enum::NativeParsingError> {
                    match value {
                        $([<$native_name _ $native>] => Ok(Self::$rust),)*
                        $($(#[cfg($cfg)] [<$native_name _ $cfg_native>] => Ok(Self::$cfg_rust),)*)*
                        _ => Err($crate::native_enum::NativeParsingError::new(stringify!($name), <i64 as ::core::convert::From<_>>::from(value)))
                    }
                }
            }

            #[allow(clippy::from_over_into)]
            impl Into<$native_name> for $name {
                fn into(self) -> $native_name {
                    self.as_raw()
                }
            }

            impl std::convert::TryFrom<$native_name> for $name {
                type Error = $crate::native_enum::NativeParsingError;
                fn try_from(value: $native_name) -> Result<Self, $crate::native_enum::NativeParsingError> {
                    Self::from_raw(value)
                }
            }
        }
    };
}
