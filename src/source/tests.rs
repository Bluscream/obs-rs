//! Unit tests for the source module that need its private items.

mod enum_tests {
    use super::super::*;

    unsafe extern "C" fn record(
        parent: *mut obs_source_t,
        child: *mut obs_source_t,
        param: *mut std::ffi::c_void,
    ) {
        // SAFETY: the test passes a `Vec<(usize, usize)>` as `param`.
        let seen = unsafe { &mut *param.cast::<Vec<(usize, usize)>>() };
        seen.push((parent as usize, child as usize));
    }

    #[test]
    fn reports_parent_and_child_to_the_libobs_callback() {
        let mut seen: Vec<(usize, usize)> = Vec::new();
        let proc_ = EnumProc {
            parent: 0x10 as *mut obs_source_t,
            callback: Some(record),
            param: (&raw mut seen).cast(),
        };
        proc_.report_raw(0x20 as *mut obs_source_t);
        proc_.report_raw(0x30 as *mut obs_source_t);
        assert_eq!(seen, [(0x10, 0x20), (0x10, 0x30)]);
    }

    #[test]
    fn missing_callback_is_a_no_op() {
        let proc_ = EnumProc {
            parent: std::ptr::null_mut(),
            callback: None,
            param: std::ptr::null_mut(),
        };
        proc_.report_raw(std::ptr::null_mut());
    }
}

mod flag_tests {
    use super::super::context::{AudioRenderContext, CreatableSourceContext};
    use super::super::traits::{AudioRenderSource, CreateError, Sourceable};
    use super::super::*;

    struct Composite;

    impl Sourceable for Composite {
        fn get_id() -> &'static CStr {
            c"flag_test_composite"
        }

        fn get_type() -> SourceType {
            SourceType::Input
        }

        fn create(
            _context: &mut CreatableSourceContext<Self>,
            _source: SourceRef,
        ) -> Result<Self, CreateError> {
            Ok(Self)
        }
    }

    impl AudioRenderSource for Composite {
        fn audio_render(&mut self, _audio: &mut AudioRenderContext) {}
    }

    /// Regression: libobs refuses to register a composite source that also
    /// sets `OBS_SOURCE_AUDIO`.
    #[test]
    fn audio_render_makes_a_composite_not_an_audio_source() {
        let info = SourceInfoBuilder::<Composite>::new()
            .enable_audio_render()
            .build();
        let flags = info.info.output_flags;
        assert_ne!(flags & OBS_SOURCE_COMPOSITE, 0);
        assert_eq!(flags & OBS_SOURCE_AUDIO, 0);
    }
}
