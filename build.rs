//! Turns the OBS major that `obs-sys-rs` selected into `obs_NN_or_later`
//! cfgs, so API gated on a minimum OBS version is written once instead of as
//! a list of every newer `obs-XX` feature, and stays correct when several
//! version features are enabled at once.

/// Every major that introduced API this crate gates on.
const GATED_MAJORS: &[u32] = &[31, 32, 33];

fn main() {
    // Set by obs-sys-rs (`links = "obs"`, `cargo:major=…`).
    let major: u32 = std::env::var("DEP_OBS_MAJOR")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or_else(|| panic!("obs-rs: DEP_OBS_MAJOR not set by obs-sys-rs"));
    for gated in GATED_MAJORS {
        println!("cargo:rustc-check-cfg=cfg(obs_{gated}_or_later)");
        if major >= *gated {
            println!("cargo:rustc-cfg=obs_{gated}_or_later");
        }
    }
}
