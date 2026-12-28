use std::path::{Path, PathBuf};

use playback_mpv::{HdrMode, SpatialAudioMode, VideoShaderUnsupportedReason};

pub const SETTING_SHADER_PRESET: &str = "gpui.shader_preset";
pub const SETTING_SPATIAL_AUDIO_MODE: &str = "gpui.spatial_audio_mode";

pub const SHADER_PRESET_COUNT: usize = 8;

const MODE_A_PATHS: &[&str] = &[
    "~~/shaders/Anime4K_Clamp_Highlights.glsl",
    "~~/shaders/Anime4K_Restore_CNN_VL.glsl",
    "~~/shaders/Anime4K_Upscale_CNN_x2_VL.glsl",
    "~~/shaders/Anime4K_AutoDownscalePre_x2.glsl",
    "~~/shaders/Anime4K_AutoDownscalePre_x4.glsl",
    "~~/shaders/Anime4K_Upscale_CNN_x2_M.glsl",
];
const MODE_B_PATHS: &[&str] = &[
    "~~/shaders/Anime4K_Clamp_Highlights.glsl",
    "~~/shaders/Anime4K_Restore_CNN_Soft_VL.glsl",
    "~~/shaders/Anime4K_Upscale_CNN_x2_VL.glsl",
    "~~/shaders/Anime4K_AutoDownscalePre_x2.glsl",
    "~~/shaders/Anime4K_AutoDownscalePre_x4.glsl",
    "~~/shaders/Anime4K_Upscale_CNN_x2_M.glsl",
];
const MODE_C_PATHS: &[&str] = &[
    "~~/shaders/Anime4K_Clamp_Highlights.glsl",
    "~~/shaders/Anime4K_Upscale_Denoise_CNN_x2_VL.glsl",
    "~~/shaders/Anime4K_AutoDownscalePre_x2.glsl",
    "~~/shaders/Anime4K_AutoDownscalePre_x4.glsl",
    "~~/shaders/Anime4K_Upscale_CNN_x2_M.glsl",
];
const MODE_AA_PATHS: &[&str] = &[
    "~~/shaders/Anime4K_Clamp_Highlights.glsl",
    "~~/shaders/Anime4K_Restore_CNN_VL.glsl",
    "~~/shaders/Anime4K_Upscale_CNN_x2_VL.glsl",
    "~~/shaders/Anime4K_Restore_CNN_M.glsl",
    "~~/shaders/Anime4K_AutoDownscalePre_x2.glsl",
    "~~/shaders/Anime4K_AutoDownscalePre_x4.glsl",
    "~~/shaders/Anime4K_Upscale_CNN_x2_M.glsl",
];
const MODE_BB_PATHS: &[&str] = &[
    "~~/shaders/Anime4K_Clamp_Highlights.glsl",
    "~~/shaders/Anime4K_Restore_CNN_Soft_VL.glsl",
    "~~/shaders/Anime4K_Upscale_CNN_x2_VL.glsl",
    "~~/shaders/Anime4K_AutoDownscalePre_x2.glsl",
    "~~/shaders/Anime4K_AutoDownscalePre_x4.glsl",
    "~~/shaders/Anime4K_Restore_CNN_Soft_M.glsl",
    "~~/shaders/Anime4K_Upscale_CNN_x2_M.glsl",
];
const MODE_CA_PATHS: &[&str] = &[
    "~~/shaders/Anime4K_Clamp_Highlights.glsl",
    "~~/shaders/Anime4K_Upscale_Denoise_CNN_x2_VL.glsl",
    "~~/shaders/Anime4K_AutoDownscalePre_x2.glsl",
    "~~/shaders/Anime4K_AutoDownscalePre_x4.glsl",
    "~~/shaders/Anime4K_Restore_CNN_M.glsl",
    "~~/shaders/Anime4K_Upscale_CNN_x2_M.glsl",
];
const FSR_PATHS: &[&str] = &["~~/shaders/FSR.glsl"];

const MODE_A_FILES: &[&str] = &[
    "Anime4K_Clamp_Highlights.glsl",
    "Anime4K_Restore_CNN_VL.glsl",
    "Anime4K_Upscale_CNN_x2_VL.glsl",
    "Anime4K_AutoDownscalePre_x2.glsl",
    "Anime4K_AutoDownscalePre_x4.glsl",
    "Anime4K_Upscale_CNN_x2_M.glsl",
];
const MODE_B_FILES: &[&str] = &[
    "Anime4K_Clamp_Highlights.glsl",
    "Anime4K_Restore_CNN_Soft_VL.glsl",
    "Anime4K_Upscale_CNN_x2_VL.glsl",
    "Anime4K_AutoDownscalePre_x2.glsl",
    "Anime4K_AutoDownscalePre_x4.glsl",
    "Anime4K_Upscale_CNN_x2_M.glsl",
];
const MODE_C_FILES: &[&str] = &[
    "Anime4K_Clamp_Highlights.glsl",
    "Anime4K_Upscale_Denoise_CNN_x2_VL.glsl",
    "Anime4K_AutoDownscalePre_x2.glsl",
    "Anime4K_AutoDownscalePre_x4.glsl",
    "Anime4K_Upscale_CNN_x2_M.glsl",
];
const MODE_AA_FILES: &[&str] = &[
    "Anime4K_Clamp_Highlights.glsl",
    "Anime4K_Restore_CNN_VL.glsl",
    "Anime4K_Upscale_CNN_x2_VL.glsl",
    "Anime4K_Restore_CNN_M.glsl",
    "Anime4K_AutoDownscalePre_x2.glsl",
    "Anime4K_AutoDownscalePre_x4.glsl",
    "Anime4K_Upscale_CNN_x2_M.glsl",
];
const MODE_BB_FILES: &[&str] = &[
    "Anime4K_Clamp_Highlights.glsl",
    "Anime4K_Restore_CNN_Soft_VL.glsl",
    "Anime4K_Upscale_CNN_x2_VL.glsl",
    "Anime4K_AutoDownscalePre_x2.glsl",
    "Anime4K_AutoDownscalePre_x4.glsl",
    "Anime4K_Restore_CNN_Soft_M.glsl",
    "Anime4K_Upscale_CNN_x2_M.glsl",
];
const MODE_CA_FILES: &[&str] = &[
    "Anime4K_Clamp_Highlights.glsl",
    "Anime4K_Upscale_Denoise_CNN_x2_VL.glsl",
    "Anime4K_AutoDownscalePre_x2.glsl",
    "Anime4K_AutoDownscalePre_x4.glsl",
    "Anime4K_Restore_CNN_M.glsl",
    "Anime4K_Upscale_CNN_x2_M.glsl",
];
const FSR_FILES: &[&str] = &["FSR.glsl"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[repr(u8)]
pub enum ShaderPreset {
    #[default]
    Off = 0,
    ModeA = 1,
    ModeB = 2,
    ModeC = 3,
    ModeAA = 4,
    ModeBB = 5,
    ModeCA = 6,
    Fsr = 7,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct InvalidShaderPreset(pub i32);

impl ShaderPreset {
    pub const ALL: [Self; SHADER_PRESET_COUNT] = [
        Self::Off,
        Self::ModeA,
        Self::ModeB,
        Self::ModeC,
        Self::ModeAA,
        Self::ModeBB,
        Self::ModeCA,
        Self::Fsr,
    ];

    pub const fn index(self) -> usize {
        self as usize
    }

    pub const fn display_name(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::ModeA => "Anime4K Mode A",
            Self::ModeB => "Anime4K Mode B",
            Self::ModeC => "Anime4K Mode C",
            Self::ModeAA => "Anime4K Mode A+A",
            Self::ModeBB => "Anime4K Mode B+B",
            Self::ModeCA => "Anime4K Mode C+A",
            Self::Fsr => "FSR",
        }
    }

    pub const fn paths(self) -> &'static [&'static str] {
        match self {
            Self::Off => &[],
            Self::ModeA => MODE_A_PATHS,
            Self::ModeB => MODE_B_PATHS,
            Self::ModeC => MODE_C_PATHS,
            Self::ModeAA => MODE_AA_PATHS,
            Self::ModeBB => MODE_BB_PATHS,
            Self::ModeCA => MODE_CA_PATHS,
            Self::Fsr => FSR_PATHS,
        }
    }

    pub const fn required_files(self) -> &'static [&'static str] {
        match self {
            Self::Off => &[],
            Self::ModeA => MODE_A_FILES,
            Self::ModeB => MODE_B_FILES,
            Self::ModeC => MODE_C_FILES,
            Self::ModeAA => MODE_AA_FILES,
            Self::ModeBB => MODE_BB_FILES,
            Self::ModeCA => MODE_CA_FILES,
            Self::Fsr => FSR_FILES,
        }
    }

    pub fn is_ready(self, shaders_dir: &Path) -> bool {
        self.required_files()
            .iter()
            .all(|file| shaders_dir.join(file).is_file())
    }
}

impl TryFrom<i32> for ShaderPreset {
    type Error = InvalidShaderPreset;

    fn try_from(value: i32) -> Result<Self, Self::Error> {
        Self::ALL
            .get(value as usize)
            .copied()
            .ok_or(InvalidShaderPreset(value))
    }
}

impl TryFrom<u8> for ShaderPreset {
    type Error = InvalidShaderPreset;

    fn try_from(value: u8) -> Result<Self, Self::Error> {
        Self::try_from(i32::from(value))
    }
}

pub fn preset_from_stored(value: &str) -> ShaderPreset {
    value
        .trim()
        .parse::<i32>()
        .ok()
        .and_then(|index| ShaderPreset::try_from(index).ok())
        .or_else(|| {
            let lower = value.trim().to_ascii_lowercase();
            ShaderPreset::ALL
                .into_iter()
                .find(|preset| preset.display_name().to_ascii_lowercase() == lower)
        })
        .unwrap_or_default()
}

pub fn preset_readiness(shaders_dir: &Path) -> [bool; SHADER_PRESET_COUNT] {
    std::array::from_fn(|index| ShaderPreset::ALL[index].is_ready(shaders_dir))
}

pub fn ensure_fsr_shader(shaders_dir: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(shaders_dir)?;
    let fsr_path = shaders_dir.join("FSR.glsl");
    if fsr_path.exists() {
        return Ok(());
    }
    let fsr_source = r#"//!HOOK MAINPRESIZED
//!BIND HOOKED
//!DESC AMD FidelityFX Super Resolution (FSR) - EASU
//!WHEN OUTPUT.w OUTPUT.h * MAINPRESIZED.w MAINPRESIZED.h * >

#ifndef FSR_RCAS_PASSTHROUGH_ALPHA
#define FSR_RCAS_PASSTHROUGH_ALPHA 0
#endif

vec4 hook() {
    vec2 pp = HOOKED_pos * HOOKED_size - 0.5;
    vec2 fp = floor(pp);
    pp -= fp;

    vec2 t = fp * HOOKED_pt + HOOKED_pt * 0.5;

    vec4 a = HOOKED_tex(t + HOOKED_pt * vec2(-1, -1));
    vec4 b = HOOKED_tex(t + HOOKED_pt * vec2( 0, -1));
    vec4 c = HOOKED_tex(t + HOOKED_pt * vec2( 1, -1));
    vec4 d = HOOKED_tex(t + HOOKED_pt * vec2(-1,  0));
    vec4 e = HOOKED_tex(t + HOOKED_pt * vec2( 0,  0));
    vec4 f = HOOKED_tex(t + HOOKED_pt * vec2( 1,  0));
    vec4 g = HOOKED_tex(t + HOOKED_pt * vec2(-1,  1));
    vec4 h = HOOKED_tex(t + HOOKED_pt * vec2( 0,  1));
    vec4 i = HOOKED_tex(t + HOOKED_pt * vec2( 1,  1));

    vec4 mn = min(min(min(d, e), min(f, b)), h);
    vec4 mx = max(max(max(d, e), max(f, b)), h);

    vec4 r = mix(mix(e, f, pp.x), mix(h, i, pp.x), pp.y);
    r = clamp(r, mn, mx);
    return r;
}
"#;
    std::fs::write(fsr_path, fsr_source)
}

pub fn ensure_shader_layout(config_dir: &Path) -> std::io::Result<()> {
    let shaders_dir = config_dir.join("shaders");
    ensure_fsr_shader(&shaders_dir)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ShaderContextCapability {
    Pending,
    Supported,
    Unsupported(VideoShaderUnsupportedReason),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ShaderConfigurationCommand {
    pub request_id: u64,
    pub paths: Vec<String>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ShaderUiProjection {
    pub active_preset: ShaderPreset,
    pub availability: [bool; SHADER_PRESET_COUNT],
    pub status: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ShaderUpdate {
    pub command: Option<ShaderConfigurationCommand>,
    pub projection: ShaderUiProjection,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct InFlightRequest {
    id: u64,
    preset: ShaderPreset,
}

#[derive(Debug, Clone)]
pub struct ShaderTracker {
    desired: ShaderPreset,
    actual: Option<ShaderPreset>,
    capability: ShaderContextCapability,
    readiness: [bool; SHADER_PRESET_COUNT],
    rejected: [bool; SHADER_PRESET_COUNT],
    in_flight: Option<InFlightRequest>,
    next_request_id: u64,
    rejection_message: Option<String>,
}

impl Default for ShaderTracker {
    fn default() -> Self {
        Self::with_readiness(ShaderPreset::Off, [false; SHADER_PRESET_COUNT])
    }
}

impl ShaderTracker {
    pub fn with_readiness(desired: ShaderPreset, readiness: [bool; SHADER_PRESET_COUNT]) -> Self {
        Self {
            desired,
            actual: None,
            capability: ShaderContextCapability::Pending,
            readiness,
            rejected: [false; SHADER_PRESET_COUNT],
            in_flight: None,
            next_request_id: 1,
            rejection_message: None,
        }
    }

    pub fn from_config_dir(config_dir: &Path, desired: ShaderPreset) -> Self {
        let shaders_dir = config_dir.join("shaders");
        let readiness = preset_readiness(&shaders_dir);
        Self::with_readiness(desired, readiness)
    }

    pub fn desired_preset(&self) -> ShaderPreset {
        self.desired
    }

    pub fn set_context_capability(&mut self, capability: ShaderContextCapability) -> ShaderUpdate {
        self.capability = capability;
        self.actual = None;
        self.in_flight = None;
        self.rejected.fill(false);
        self.rejection_message = None;
        self.reconcile()
    }

    pub fn context_torn_down(&mut self) -> ShaderUpdate {
        self.set_context_capability(ShaderContextCapability::Pending)
    }

    pub fn refresh_readiness(&mut self, config_dir: &Path) -> ShaderUpdate {
        let readiness = preset_readiness(&config_dir.join("shaders"));
        if self.readiness != readiness {
            self.readiness = readiness;
            self.rejected.fill(false);
            self.rejection_message = None;
        }
        self.reconcile()
    }

    pub fn select(&mut self, preset: ShaderPreset) -> Option<ShaderUpdate> {
        if preset != ShaderPreset::Off && !self.projection().availability[preset.index()] {
            return None;
        }
        self.desired = preset;
        self.rejection_message = None;
        Some(self.reconcile())
    }

    pub fn configured(&mut self, request_id: u64) -> Option<ShaderUpdate> {
        let request = self.in_flight.filter(|request| request.id == request_id)?;
        self.in_flight = None;
        self.actual = Some(request.preset);
        Some(self.reconcile())
    }

    pub fn rejected(&mut self, request_id: u64, message: String) -> Option<ShaderUpdate> {
        let request = self.in_flight.filter(|request| request.id == request_id)?;
        self.in_flight = None;
        self.actual = Some(ShaderPreset::Off);
        if request.preset != ShaderPreset::Off {
            self.rejected[request.preset.index()] = true;
        }
        self.rejection_message = Some(format!(
            "Could not enable {}: {message}. Playing without upscaling.",
            request.preset.display_name()
        ));
        Some(self.reconcile())
    }

    fn target_preset(&self) -> ShaderPreset {
        match self.capability {
            ShaderContextCapability::Supported
                if self.readiness[self.desired.index()] && !self.rejected[self.desired.index()] =>
            {
                self.desired
            }
            ShaderContextCapability::Pending
            | ShaderContextCapability::Supported
            | ShaderContextCapability::Unsupported(_) => ShaderPreset::Off,
        }
    }

    fn reconcile(&mut self) -> ShaderUpdate {
        let target = self.target_preset();
        let already_pending = self
            .in_flight
            .is_some_and(|request| request.preset == target);
        let command =
            if already_pending || (self.in_flight.is_none() && self.actual == Some(target)) {
                None
            } else {
                let request_id = self.next_request_id;
                self.next_request_id = self.next_request_id.wrapping_add(1).max(1);
                self.in_flight = Some(InFlightRequest {
                    id: request_id,
                    preset: target,
                });
                Some(ShaderConfigurationCommand {
                    request_id,
                    paths: target
                        .paths()
                        .iter()
                        .map(|path| (*path).to_owned())
                        .collect(),
                })
            };
        ShaderUpdate {
            command,
            projection: self.projection(),
        }
    }

    pub fn projection(&self) -> ShaderUiProjection {
        let mut availability = [false; SHADER_PRESET_COUNT];
        availability[ShaderPreset::Off.index()] = true;
        if self.capability == ShaderContextCapability::Supported {
            for preset in ShaderPreset::ALL.into_iter().skip(1) {
                availability[preset.index()] =
                    self.readiness[preset.index()] && !self.rejected[preset.index()];
            }
        }

        let status = match self.capability {
            ShaderContextCapability::Pending => "Checking GPU support…".to_owned(),
            ShaderContextCapability::Unsupported(reason) => reason.to_string(),
            ShaderContextCapability::Supported => self.supported_status(),
        };
        ShaderUiProjection {
            active_preset: self.actual.unwrap_or(ShaderPreset::Off),
            availability,
            status,
        }
    }

    fn supported_status(&self) -> String {
        if let Some(message) = &self.rejection_message {
            return message.clone();
        }
        if self.desired != ShaderPreset::Off && !self.readiness[self.desired.index()] {
            return format!(
                "{} files are not ready. Playing without upscaling.",
                self.desired.display_name()
            );
        }
        if self.in_flight.is_some() {
            return format!("Applying {}…", self.target_preset().display_name());
        }
        match self.actual.unwrap_or(ShaderPreset::Off) {
            ShaderPreset::Off => "Upscaling is off.".to_owned(),
            preset => format!("Active: {}", preset.display_name()),
        }
    }
}

pub fn spatial_audio_mode_id(mode: SpatialAudioMode) -> &'static str {
    match mode {
        SpatialAudioMode::Disabled => "disabled",
        SpatialAudioMode::OmniphonySpatial => "omniphony",
        SpatialAudioMode::BinauralHrtf => "binaural-hrtf",
        SpatialAudioMode::SurroundMatrix => "surround-matrix",
    }
}

pub fn spatial_audio_mode_label(mode: SpatialAudioMode) -> &'static str {
    match mode {
        SpatialAudioMode::Disabled => "Disabled",
        SpatialAudioMode::OmniphonySpatial => "Omniphony 3D",
        SpatialAudioMode::BinauralHrtf => "Binaural HRTF",
        SpatialAudioMode::SurroundMatrix => "7.1 Virtual Surround",
    }
}

pub fn parse_spatial_audio_mode(value: &str) -> Option<SpatialAudioMode> {
    match value.trim().to_ascii_lowercase().as_str() {
        "disabled" => Some(SpatialAudioMode::Disabled),
        "omniphony" | "omniphony 3d" | "omniphony-spatial" => {
            Some(SpatialAudioMode::OmniphonySpatial)
        }
        "binaural-hrtf" | "binaural hrtf" => Some(SpatialAudioMode::BinauralHrtf),
        "surround-matrix" | "7.1 virtual surround" => Some(SpatialAudioMode::SurroundMatrix),
        _ => None,
    }
}

pub fn hdr_mode_label(mode: HdrMode) -> &'static str {
    match mode {
        HdrMode::Auto => "Auto",
        HdrMode::Passthrough => "Passthrough",
        HdrMode::ToneMap => "Tone-map",
        HdrMode::Disabled => "Disabled",
    }
}

pub fn hdr_mode_index(mode: HdrMode) -> i32 {
    match mode {
        HdrMode::Auto => 0,
        HdrMode::Passthrough => 1,
        HdrMode::ToneMap => 2,
        HdrMode::Disabled => 3,
    }
}

pub fn hdr_mode_from_index(index: i32) -> HdrMode {
    match index {
        1 => HdrMode::Passthrough,
        2 => HdrMode::ToneMap,
        3 => HdrMode::Disabled,
        _ => HdrMode::Auto,
    }
}

pub fn subtitle_position_from_offset(offset_percent: f32) -> f64 {
    f64::from(100.0 - offset_percent.clamp(0.0, 100.0))
}

pub fn expand_language_code(code: &str) -> String {
    match code.to_lowercase().as_str() {
        "eng" | "en" | "english" => "eng,en,enUS,en-US,english".to_owned(),
        "spa" | "es" | "spanish" => "spa,es,esES,es-ES,spanish".to_owned(),
        "fra" | "fr" | "french" => "fra,fre,fr,frFR,fr-FR,french".to_owned(),
        "deu" | "de" | "german" => "deu,ger,de,deDE,de-DE,german".to_owned(),
        "ita" | "it" | "italian" => "ita,it,itIT,it-IT,italian".to_owned(),
        "por" | "pt" | "portuguese" => "por,pt,ptPT,pt-PT,ptBR,pt-BR,portuguese".to_owned(),
        "rus" | "ru" | "russian" => "rus,ru,ruRU,ru-RU,russian".to_owned(),
        "jpn" | "ja" | "japanese" => "jpn,ja,jaJP,ja-JP,japanese".to_owned(),
        "kor" | "ko" | "korean" => "kor,ko,koKR,ko-KR,korean".to_owned(),
        "zho" | "zh" | "chi" | "chinese" => "zho,chi,zh,zhCN,zh-CN,zhTW,zh-TW,chinese".to_owned(),
        "ara" | "ar" | "arabic" => "ara,ar,arSA,ar-SA,arabic".to_owned(),
        "hin" | "hi" | "hindi" => "hin,hi,hiIN,hi-IN,hindi".to_owned(),
        "nld" | "nl" | "dutch" => "nld,dut,nl,nlNL,nl-NL,dutch".to_owned(),
        "pol" | "pl" | "polish" => "pol,pl,plPL,pl-PL,polish".to_owned(),
        "tur" | "tr" | "turkish" => "tur,tr,trTR,tr-TR,turkish".to_owned(),
        "swe" | "sv" | "swedish" => "swe,sv,svSE,sv-SE,swedish".to_owned(),
        "nor" | "no" | "norwegian" => "nor,no,noNO,no-NO,norwegian".to_owned(),
        "dan" | "da" | "danish" => "dan,da,daDK,da-DK,danish".to_owned(),
        "fin" | "fi" | "finnish" => "fin,fi,fiFI,fi-FI,finnish".to_owned(),
        "ces" | "cs" | "czech" => "ces,cze,cs,csCZ,cs-CZ,czech".to_owned(),
        "hun" | "hu" | "hungarian" => "hun,hu,huHU,hu-HU,hungarian".to_owned(),
        "ron" | "ro" | "romanian" => "ron,rum,ro,roRO,ro-RO,romanian".to_owned(),
        "ell" | "el" | "greek" => "ell,gre,el,elGR,el-GR,greek".to_owned(),
        "heb" | "he" | "hebrew" => "heb,he,heIL,he-IL,hebrew".to_owned(),
        "tha" | "th" | "thai" => "tha,th,thTH,th-TH,thai".to_owned(),
        "vie" | "vi" | "vietnamese" => "vie,vi,viVN,vi-VN,vietnamese".to_owned(),
        "ind" | "id" | "indonesian" => "ind,id,idID,id-ID,indonesian".to_owned(),
        "ukr" | "uk" | "ukrainian" => "ukr,uk,ukUA,uk-UA,ukrainian".to_owned(),
        "bul" | "bg" | "bulgarian" => "bul,bg,bgBG,bg-BG,bulgarian".to_owned(),
        "hrv" | "hr" | "croatian" => "hrv,hr,hrHR,hr-HR,croatian".to_owned(),
        "slk" | "sk" | "slovak" => "slk,slo,sk,skSK,sk-SK,slovak".to_owned(),
        "slv" | "sl" | "slovenian" => "slv,sl,slSI,sl-SI,slovenian".to_owned(),
        "srp" | "sr" | "serbian" => "srp,sr,srRS,sr-RS,serbian".to_owned(),
        "cat" | "ca" | "catalan" => "cat,ca,caES,ca-ES,catalan".to_owned(),
        "tgl" | "tl" | "fil" | "tagalog" | "filipino" => {
            "tgl,tl,fil,tlPH,tl-PH,filipino,tagalog".to_owned()
        }
        "msa" | "ms" | "malay" => "msa,may,ms,msMY,ms-MY,malay".to_owned(),
        "fas" | "fa" | "persian" => "fas,per,fa,faIR,fa-IR,persian".to_owned(),
        "ben" | "bn" | "bengali" => "ben,bn,bnBD,bn-BD,bengali".to_owned(),
        "tam" | "ta" | "tamil" => "tam,ta,taIN,ta-IN,tamil".to_owned(),
        "tel" | "te" | "telugu" => "tel,te,teIN,te-IN,telugu".to_owned(),
        "mar" | "mr" | "marathi" => "mar,mr,mrIN,mr-IN,marathi".to_owned(),
        "urd" | "ur" | "urdu" => "urd,ur,urPK,ur-PK,urdu".to_owned(),
        "mal" | "ml" | "malayalam" => "mal,ml,mlIN,ml-IN,malayalam".to_owned(),
        "kan" | "kn" | "kannada" => "kan,kn,knIN,kn-IN,kannada".to_owned(),
        "guj" | "gu" | "gujarati" => "guj,gu,guIN,gu-IN,gujarati".to_owned(),
        "pan" | "pa" | "punjabi" => "pan,pa,paIN,pa-IN,punjabi".to_owned(),
        "afr" | "af" | "afrikaans" => "afr,af,afZA,af-ZA,afrikaans".to_owned(),
        "sqi" | "sq" | "albanian" => "sqi,alb,sq,sqAL,sq-AL,albanian".to_owned(),
        "amh" | "am" | "amharic" => "amh,am,amET,am-ET,amharic".to_owned(),
        "hye" | "hy" | "armenian" => "hye,arm,hy,hyAM,hy-AM,armenian".to_owned(),
        "aze" | "az" | "azerbaijani" => "aze,az,azAZ,az-AZ,azerbaijani".to_owned(),
        "eus" | "eu" | "basque" => "eus,baq,eu,euES,eu-ES,basque".to_owned(),
        "bel" | "be" | "belarusian" => "bel,be,beBY,be-BY,belarusian".to_owned(),
        "bos" | "bs" | "bosnian" => "bos,bs,bsBA,bs-BA,bosnian".to_owned(),
        "mya" | "my" | "burmese" => "mya,bur,my,myMM,my-MM,burmese".to_owned(),
        "khm" | "km" | "khmer" => "khm,km,kmKH,km-KH,khmer".to_owned(),
        "kat" | "ka" | "georgian" => "kat,geo,ka,kaGE,ka-GE,georgian".to_owned(),
        "isl" | "is" | "icelandic" => "isl,ice,is,isIS,is-IS,icelandic".to_owned(),
        "kaz" | "kk" | "kazakh" => "kaz,kk,kkKZ,kk-KZ,kazakh".to_owned(),
        "lao" | "lo" => "lao,lo,loLA,lo-LA,lao".to_owned(),
        "lav" | "lv" | "latvian" => "lav,lv,lvLV,lv-LV,latvian".to_owned(),
        "lit" | "lt" | "lithuanian" => "lit,lt,ltLT,lt-LT,lithuanian".to_owned(),
        "mkd" | "mk" | "macedonian" => "mkd,mac,mk,mkMK,mk-MK,macedonian".to_owned(),
        "mon" | "mn" | "mongolian" => "mon,mn,mnMN,mn-MN,mongolian".to_owned(),
        "nep" | "ne" | "nepali" => "nep,ne,neNP,ne-NP,nepali".to_owned(),
        "sin" | "si" | "sinhala" => "sin,si,siLK,si-LK,sinhala".to_owned(),
        "swa" | "sw" | "swahili" => "swa,sw,swKE,sw-KE,swahili".to_owned(),
        "uzb" | "uz" | "uzbek" => "uzb,uz,uzUZ,uz-UZ,uzbek".to_owned(),
        "cym" | "cy" | "welsh" => "cym,wel,cy,cyGB,cy-GB,welsh".to_owned(),
        "zul" | "zu" | "zulu" => "zul,zu,zuZA,zu-ZA,zulu".to_owned(),
        "est" | "et" | "estonian" => "est,et,etEE,et-EE,estonian".to_owned(),
        "glg" | "gl" | "galician" => "glg,gl,glES,gl-ES,galician".to_owned(),
        "hau" | "ha" | "hausa" => "hau,ha,haNG,ha-NG,hausa".to_owned(),
        "jav" | "jv" | "javanese" => "jav,jv,jvID,jv-ID,javanese".to_owned(),
        "mlt" | "mt" | "maltese" => "mlt,mt,mtMT,mt-MT,maltese".to_owned(),
        "mri" | "mi" | "maori" => "mri,mao,mi,miNZ,mi-NZ,maori".to_owned(),
        "som" | "so" | "somali" => "som,so,soSO,so-SO,somali".to_owned(),
        "tgk" | "tg" | "tajik" => "tgk,tg,tgTJ,tg-TJ,tajik".to_owned(),
        "yor" | "yo" | "yoruba" => "yor,yo,yoNG,yo-NG,yoruba".to_owned(),
        "ibo" | "ig" | "igbo" => "ibo,ig,igNG,ig-NG,igbo".to_owned(),
        "kin" | "rw" | "kinyarwanda" => "kin,rw,rwRW,rw-RW,kinyarwanda".to_owned(),
        "xho" | "xh" | "xhosa" => "xho,xh,xhZA,xh-ZA,xhosa".to_owned(),
        "snd" | "sd" | "sindhi" => "snd,sd,sdPK,sd-PK,sindhi".to_owned(),
        "pus" | "ps" | "pashto" => "pus,ps,psAF,ps-AF,pashto".to_owned(),
        "nob" | "nb" | "norwegian bokmal" => "nob,nb,nbNO,nb-NO,norwegian bokmal".to_owned(),
        "ltz" | "lb" | "luxembourgish" => "ltz,lb,lbLU,lb-LU,luxembourgish".to_owned(),
        "kmr" | "ku" | "kurdish" => "kmr,ku,kuTR,ku-TR,kurdish".to_owned(),
        "fry" | "fy" | "frisian" => "fry,fy,fyNL,fy-NL,frisian".to_owned(),
        "bre" | "br" | "breton" => "bre,br,brFR,br-FR,breton".to_owned(),
        "prs" => "prs,fa-AF,dari".to_owned(),
        "pob" => "pob,pt-BR,pt,portuguese".to_owned(),
        "moh" => "moh,mohawk".to_owned(),
        "nno" | "nn" => "nno,nn,nnNO,nn-NO,norwegian nynorsk".to_owned(),
        "zht" | "zh-tw" | "zh_hant" => "zht,zh-TW,zh-Hant,chinese traditional".to_owned(),
        other if other.len() == 3 => {
            let prefix = &other[..2];
            format!("{other},{prefix}")
        }
        other => other.to_owned(),
    }
}

pub fn resolve_spatial_audio_sofa_path(config_dir: &Path) -> Option<PathBuf> {
    std::env::var_os("STREMIO_SOFA_PATH")
        .filter(|path| !path.is_empty())
        .map(PathBuf::from)
        .or_else(|| Some(config_dir.join("hrtf").join("default.sofa")))
}

pub fn omniphony_config_path(config_dir: &Path) -> PathBuf {
    config_dir.join("omniphony").join("config.yaml")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spatial_mode_round_trips() {
        for mode in [
            SpatialAudioMode::Disabled,
            SpatialAudioMode::OmniphonySpatial,
            SpatialAudioMode::BinauralHrtf,
            SpatialAudioMode::SurroundMatrix,
        ] {
            let id = spatial_audio_mode_id(mode);
            assert_eq!(parse_spatial_audio_mode(id), Some(mode));
        }
        assert_eq!(
            parse_spatial_audio_mode("Omniphony 3D"),
            Some(SpatialAudioMode::OmniphonySpatial)
        );
        assert_eq!(parse_spatial_audio_mode("unknown"), None);
    }

    #[test]
    fn hdr_mode_round_trips() {
        for mode in [
            HdrMode::Auto,
            HdrMode::Passthrough,
            HdrMode::ToneMap,
            HdrMode::Disabled,
        ] {
            assert_eq!(hdr_mode_from_index(hdr_mode_index(mode)), mode);
        }
        assert_eq!(hdr_mode_from_index(99), HdrMode::Auto);
    }

    #[test]
    fn subtitle_position_matches_slint_semantics() {
        assert_eq!(subtitle_position_from_offset(0.0), 100.0);
        assert_eq!(subtitle_position_from_offset(5.0), 95.0);
        assert_eq!(subtitle_position_from_offset(100.0), 0.0);
    }

    #[test]
    fn language_expansion_covers_common_codes() {
        assert!(expand_language_code("eng").contains("enUS"));
        assert!(
            expand_language_code("pt-BR").contains("pob")
                || expand_language_code("pob").contains("pt-BR")
        );
        assert_eq!(expand_language_code("custom"), "custom");
        assert_eq!(expand_language_code("deu"), "deu,ger,de,deDE,de-DE,german");
    }

    #[test]
    fn shader_preset_round_trips() {
        for preset in ShaderPreset::ALL {
            assert_eq!(preset_from_stored(&(preset as i32).to_string()), preset);
        }
        assert_eq!(preset_from_stored("off"), ShaderPreset::Off);
        assert_eq!(preset_from_stored("nope"), ShaderPreset::Off);
    }
}
