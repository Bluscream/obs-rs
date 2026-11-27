//! "Kitchen Sink Service": a streaming service implementing every service
//! callback. `can_try_to_connect` is always false, so even if it is picked
//! in OBS's Stream settings nothing is ever sent anywhere.

use std::ffi::{CStr, CString};

use obs_rs::data::DataObj;
use obs_rs::output::OutputRef;
use obs_rs::properties::{Properties, TextProp, TextType};
use obs_rs::service::{
    ActivateService, ApplyEncoderSettingsService, CanTryToConnectService, ConnectInfo,
    CreatableServiceContext, DeactivateService, GetConnectInfoService, GetDefaultsService,
    GetKeyService, GetMaxBitrateService, GetMaxFpsService, GetNameService, GetOutputTypeService,
    GetPasswordService, GetPropertiesService, GetProtocolService, GetSupportedAudioCodecsService,
    GetSupportedResolutionsService, GetSupportedVideoCodecsService, GetUrlService,
    GetUsernameService, InitializeService, Resolution, ServiceRef, Serviceable, UpdateService,
};
use obs_rs::source::traits::CreateError;

use crate::LOG_PREFIX;

/// Registered service id.
pub const ID: &CStr = c"kitchen_sink_service";

/// The service's state; strings are kept as `CString` so the getters can
/// hand libobs stable pointers.
pub struct KitchenSinkService {
    url: CString,
    key: CString,
}

impl KitchenSinkService {
    fn apply(&mut self, settings: &DataObj) {
        if let Some(url) = settings.get::<CString>(c"server") {
            self.url = url;
        }
        if let Some(key) = settings.get::<CString>(c"key") {
            self.key = key;
        }
    }
}

impl Serviceable for KitchenSinkService {
    fn get_id() -> &'static CStr {
        ID
    }

    fn create(
        context: &mut CreatableServiceContext<'_>,
        _service: ServiceRef,
    ) -> Result<Self, CreateError> {
        let mut service = Self {
            url: c"rtmp://127.0.0.1/kitchen-sink".to_owned(),
            key: CString::default(),
        };
        service.apply(&context.settings);
        Ok(service)
    }
}

impl GetNameService for KitchenSinkService {
    fn get_name() -> &'static CStr {
        c"Kitchen Sink Service (obs-rs test, never connects)"
    }
}

impl ActivateService for KitchenSinkService {
    fn activate(&mut self, settings: &mut DataObj) {
        self.apply(settings);
        log::info!("{LOG_PREFIX} service activated");
    }
}

impl DeactivateService for KitchenSinkService {
    fn deactivate(&mut self) {
        log::info!("{LOG_PREFIX} service deactivated");
    }
}

impl UpdateService for KitchenSinkService {
    fn update(&mut self, settings: &mut DataObj) {
        self.apply(settings);
    }
}

impl GetDefaultsService for KitchenSinkService {
    fn get_defaults(settings: &mut DataObj) {
        settings.set_default::<CString>(c"server", c"rtmp://127.0.0.1/kitchen-sink".to_owned());
    }
}

impl GetPropertiesService for KitchenSinkService {
    fn get_properties(&self) -> Properties {
        let mut props = Properties::new();
        props
            .add(c"server", c"Server", TextProp::new(TextType::Default))
            .add(c"key", c"Stream key", TextProp::new(TextType::Password));
        props
    }
}

impl InitializeService for KitchenSinkService {
    fn initialize(&mut self, output: &mut OutputRef) -> bool {
        log::info!(
            "{LOG_PREFIX} service initialize for output {:?}",
            output.output_id()
        );
        false
    }
}

impl GetUrlService for KitchenSinkService {
    fn get_url(&self) -> Option<&CStr> {
        Some(&self.url)
    }
}

impl GetKeyService for KitchenSinkService {
    fn get_key(&self) -> Option<&CStr> {
        (!self.key.is_empty()).then_some(self.key.as_c_str())
    }
}

impl GetUsernameService for KitchenSinkService {
    fn get_username(&self) -> Option<&CStr> {
        None
    }
}

impl GetPasswordService for KitchenSinkService {
    fn get_password(&self) -> Option<&CStr> {
        None
    }
}

impl ApplyEncoderSettingsService for KitchenSinkService {
    fn apply_encoder_settings(
        &mut self,
        video_encoder_settings: Option<&mut DataObj>,
        audio_encoder_settings: Option<&mut DataObj>,
    ) {
        if let Some(video) = video_encoder_settings {
            video.set_int(c"bitrate", 2500);
        }
        if let Some(audio) = audio_encoder_settings {
            audio.set_int(c"bitrate", 128);
        }
    }
}

impl GetOutputTypeService for KitchenSinkService {
    fn get_output_type(&self) -> Option<&CStr> {
        Some(c"rtmp_output")
    }
}

impl GetSupportedResolutionsService for KitchenSinkService {
    fn get_supported_resolutions(&self) -> Vec<Resolution> {
        vec![Resolution::new(1920, 1080), Resolution::new(1280, 720)]
    }
}

impl GetMaxFpsService for KitchenSinkService {
    fn get_max_fps(&self) -> i32 {
        60
    }
}

impl GetMaxBitrateService for KitchenSinkService {
    fn get_max_bitrate(&self) -> (i32, i32) {
        (6000, 160)
    }
}

impl GetSupportedVideoCodecsService for KitchenSinkService {
    fn get_supported_video_codecs(&self) -> Vec<CString> {
        vec![c"h264".to_owned(), c"hevc".to_owned()]
    }
}

impl GetSupportedAudioCodecsService for KitchenSinkService {
    fn get_supported_audio_codecs(&self) -> Vec<CString> {
        vec![c"aac".to_owned()]
    }
}

impl GetProtocolService for KitchenSinkService {
    fn get_protocol(&self) -> Option<&CStr> {
        Some(c"RTMP")
    }
}

impl GetConnectInfoService for KitchenSinkService {
    fn get_connect_info(&self, kind: ConnectInfo) -> Option<&CStr> {
        match kind {
            ConnectInfo::ServerUrl => Some(&self.url),
            ConnectInfo::StreamKey => self.get_key(),
            _ => None,
        }
    }
}

impl CanTryToConnectService for KitchenSinkService {
    fn can_try_to_connect(&self) -> bool {
        false
    }
}

/// Registers the service.
pub fn register(load: &mut obs_rs::module::LoadContext) {
    let info = load
        .create_service_builder::<KitchenSinkService>()
        .enable_get_name()
        .enable_activate()
        .enable_deactivate()
        .enable_update()
        .enable_get_defaults()
        .enable_get_properties()
        .enable_initialize()
        .enable_get_url()
        .enable_get_key()
        .enable_get_username()
        .enable_get_password()
        .enable_apply_encoder_settings()
        .enable_get_output_type()
        .enable_get_supported_resolutions()
        .enable_get_max_fps()
        .enable_get_max_bitrate()
        .enable_get_supported_video_codecs()
        .enable_get_supported_audio_codecs()
        .enable_get_protocol()
        .enable_get_connect_info()
        .enable_can_try_to_connect()
        .build();
    load.register_service(info);
}

/// Creates a private instance and reads it back through every `ServiceRef`
/// getter. The stream key is never logged.
pub fn probe() -> String {
    let mut settings = DataObj::new();
    settings.set_string(c"server", c"rtmp://127.0.0.1/probe");
    settings.set_string(c"key", c"not-logged");
    let mut service = match ServiceRef::new_private(ID, c"kitchen sink probe", Some(settings)) {
        Ok(service) => service,
        Err(err) => return format!("Service create failed: {err}"),
    };
    let mut update = DataObj::new();
    update.set_string(c"server", c"rtmp://127.0.0.1/updated");
    service.update(&mut update);
    let mut video = DataObj::new();
    let mut audio = DataObj::new();
    service.apply_encoder_settings(Some(&mut video), Some(&mut audio));
    format!(
        "Service {:?} ({:?}, {:?}) url={:?} protocol={:?} fps={} bitrate={:?} res={} can_connect={} \
         key_set={} video_bitrate={:?} display={:?}",
        service.name(),
        service.service_id(),
        service.type_id(),
        service.connect_info(ConnectInfo::ServerUrl),
        service.protocol(),
        service.max_fps(),
        service.max_bitrate(),
        service.supported_resolutions().len(),
        service.can_try_to_connect(),
        service.connect_info(ConnectInfo::StreamKey).is_some(),
        video.get_int(c"bitrate"),
        ServiceRef::display_name_for(ID),
    )
}
