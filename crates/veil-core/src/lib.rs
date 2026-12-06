pub mod crypto;
pub mod error;
pub mod fingerprint;
pub mod profile;

pub use crypto::SecretBox;
pub use error::{Result, VeilError};
pub use fingerprint::{
    default_fonts_for, detect_host_windows_platform_version, FingerprintConfig,
    FingerprintGenerator, GeoLocation, NoiseMode, OsType, StealthMode, WebRtcMode,
};
pub use profile::{
    builtin_templates, AddKernelRequest, CloneProfileRequest, CreateProfileRequest,
    CreateTemplateRequest, DetectedProxy, GeoProbeResult, InstantiateTemplateRequest,
    KernelEntry, KernelKind, Profile, ProfileTemplate, ProfileWithStatus, ProxyConfig,
    ProxyProtocol, RuntimeProfileStatus, StartProfileOptions, UpdateProfileRequest,
    UpdateTemplateRequest,
};
