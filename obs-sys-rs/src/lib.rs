#![allow(non_upper_case_globals)]
#![allow(non_camel_case_types)]
#![allow(non_snake_case)]
#![allow(improper_ctypes)]
#![allow(unknown_lints)]
#![allow(unnecessary_transmutes)]
#![allow(clippy::all)]
// The crate is bindgen output; pedantic and SAFETY-comment lints do not apply to it.
#![allow(clippy::pedantic, clippy::undocumented_unsafe_blocks)]
// Doc comments are copied verbatim from the OBS C headers.
#![allow(rustdoc::broken_intra_doc_links, rustdoc::bare_urls)]
include!(concat!(env!("OUT_DIR"), "/bindings.rs"));

pub type size_t = usize; // Why isn't this in the bindings???

pub const OBS_TARGET_MAJOR: &str = env!("OBS_TARGET_MAJOR");
pub const OBS_TARGET_VERSION: &str = env!("OBS_TARGET_VERSION");
