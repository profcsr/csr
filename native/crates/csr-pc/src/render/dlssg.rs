//! NVIDIA's DLSS frame generation, through the same part of the driver as DLSS ([`super::dlss`]). From an earlier fork's `dlssfg.rs` (GPL-3.0-or-later; see NOTICE.md).
//!
//! Its model is `nvngx_dlssg.dll` in one of the folders DLSS's is looked for in. Without one there the driver may take one of its own: that of driver
//! 621.40 (310.2.1) made the feature and then refused every picture (0xbad00005), where 310.9.16 made them all (RTX 5070). A picture refused so
//! has the versions of the two models loaded compared, and the log names both where they differ ([`versions_differ`]).
use std::ffi::c_void;

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT;
use windows::core::Interface;

use super::dlss::{Map, NGX, ONE, Params, held, slot, well};
use super::generate::{Inputs, MOST, View, single};

/// `NVSDK_NGX_Feature_FrameGeneration`.
const FEATURE: i32 = 11;

/// What the driver's part says of it: how many pictures to a frame at the most, or why none.
pub(super) fn able(can: Map) -> Result<u32, String> {
    let number = |name| can.get(slot::GET_I32, name);
    if number(c"FrameGeneration.NeedsUpdatedDriver").is_some_and(|v| v != 0) {
        let least = [c"FrameGeneration.MinDriverVersionMajor", c"FrameGeneration.MinDriverVersionMinor"].map(|n| can.get(slot::GET_U32, n));
        return Err(format!("the driver is too old for it (at least {least:?})"));
    }
    if number(c"FrameGeneration.Available") != Some(1) {
        let why = number(c"FrameGeneration.FeatureInitResult");
        return Err(format!("this card, driver or Windows has none, or nvngx_dlssg.dll is missing ({why:x?})"));
    }
    Ok(can.get(slot::GET_U32, c"DLSSG.MultiFrameCountMax").unwrap_or(1).clamp(1, MOST))
}

/// What a feature is made for.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) struct For {
    pub(super) size: [u32; 2],
    pub(super) format: DXGI_FORMAT,
    pub(super) render: [u32; 2],
}

/// Goes when the last list that used it has run: whoever records with it keeps it until then.
pub(super) struct Feature {
    handle: usize,
    params: usize,
    pub(super) of: For,
}

impl Drop for Feature {
    fn drop(&mut self) {
        let Some(ngx) = NGX.get() else { return };
        let _one = held(&ONE);
        // SAFETY: made by the library for us; no list uses it any more.
        unsafe {
            (ngx.release)(self.handle as *mut c_void);
            (ngx.destroy)(self.params as *mut Params);
        }
    }
}

impl Feature {
    /// `list` is open.
    pub(super) fn new(list: &ID3D12GraphicsCommandList7, of: For) -> Result<Feature, String> {
        let ngx = NGX.get().ok_or("the driver's part is not there")?;
        let _one = held(&ONE);
        let mut params = std::ptr::null_mut();
        // SAFETY: a place for the answer.
        let said = unsafe { (ngx.allocate)(&mut params) };
        if !well(said) || params.is_null() {
            return Err(format!("no parameters ({said:#x})"));
        }
        let map = Map(params);
        for (name, value) in [
            (c"CreationNodeMask", 1),
            (c"VisibilityNodeMask", 1),
            (c"Width", of.size[0]),
            (c"Height", of.size[1]),
            (c"DLSSG.BackbufferFormat", of.format.0 as u32),
            (c"DLSSG.InternalWidth", of.render[0]),
            (c"DLSSG.InternalHeight", of.render[1]),
            (c"DLSSG.DynamicResolution", 0),
        ] {
            map.u32(name, value);
        }
        let mut handle = std::ptr::null_mut();
        // SAFETY: an open list of ours, the parameters just filled, a place for the answer.
        let said = unsafe { (ngx.create)(list.as_raw(), FEATURE, params, &mut handle) };
        if !well(said) || handle.is_null() {
            // SAFETY: made just now.
            unsafe { (ngx.destroy)(params) };
            return Err(format!("{of:?} is refused ({said:#x})"));
        }
        tracing::info!("frame generation: DLSS's is made for {of:?}");
        Ok(Feature { handle: handle as usize, params: params as usize, of })
    }
}

/// What one frame's pictures are made of, whoever makes them (`screen_generated.rs`).
pub(super) struct Work<'a> {
    /// The engine's picture without the interface, and where the generated ones go.
    pub(super) picture: &'a ID3D12Resource,
    pub(super) into: &'a [ID3D12Resource],
    pub(super) inputs: &'a Inputs,
    pub(super) view: &'a View,
    pub(super) earlier: &'a View,
    pub(super) reset: bool,
    /// The picture is made for a screen in HDR.
    pub(super) bright: bool,
    /// How the picture was turned after it was drawn ([`super::warp`]).
    pub(super) field: Option<&'a ID3D12Resource>,
}

impl Work<'_> {
    /// Records all of them.
    ///
    /// # Safety
    /// `list` is open; all textures lie for it as the library wants them (what it reads for shaders to read, what it writes for them to write), and
    /// live, as does the feature, until the list has run.
    pub(super) unsafe fn record(&self, feature: &Feature, list: &ID3D12GraphicsCommandList7) -> Result<(), String> {
        let ngx = NGX.get().ok_or("the driver's part is not there")?;
        let map = Map(feature.params as *mut Params);
        let (said, view) = (&self.inputs.said, self.view);
        let (to_clip, from_clip) = (single(&view.to_clip), single(&view.from_clip));
        let (to_earlier, from_earlier) = (single(&view.to(self.earlier)), single(&self.earlier.to(view)));
        let same: [[f32; 4]; 4] = std::array::from_fn(|i| std::array::from_fn(|j| f32::from(u8::from(i == j))));
        let _one = held(&ONE);
        for (name, texture) in [(c"DLSSG.Backbuffer", self.picture), (c"DLSSG.MVecs", &self.inputs.copies.vectors), (c"DLSSG.Depth", &self.inputs.copies.depth)] {
            map.resource(name, texture.as_raw());
        }
        for name in [c"DLSSG.HUDLess", c"DLSSG.UI", c"DLSSG.UIAlpha", c"DLSSG.OutputReal", c"DLSSG.OutputDisableInterpolation"] {
            map.resource(name, std::ptr::null_mut());
        }
        map.resource(c"DLSSG.BidirectionalDistortionField", self.field.map_or(std::ptr::null_mut(), |f| f.as_raw()));
        for (name, matrix) in [
            (c"DLSSG.CameraViewToClip", &to_clip),
            (c"DLSSG.ClipToCameraView", &from_clip),
            (c"DLSSG.ClipToLensClip", &same),
            (c"DLSSG.ClipToPrevClip", &to_earlier),
            (c"DLSSG.PrevClipToClip", &from_earlier),
        ] {
            map.pointer(name, matrix.as_ptr().cast());
        }
        let or_one = |v: f32| if v == 0.0 { 1.0 } else { v };
        let [right, up, forward, at] = view.axes();
        for (name, value) in [
            // (On the screen: twice as much, and upwards.)
            (c"DLSSG.JitterOffsetX", 2.0 * said.jitter[0] / said.render[0].max(1) as f32),
            (c"DLSSG.JitterOffsetY", -2.0 * said.jitter[1] / said.render[1].max(1) as f32),
            (c"DLSSG.MvecScaleX", or_one(said.vectors_scale[0])),
            (c"DLSSG.MvecScaleY", or_one(said.vectors_scale[1])),
            (c"DLSSG.CameraPinholeOffsetX", 0.0),
            (c"DLSSG.CameraPinholeOffsetY", 0.0),
            (c"DLSSG.CameraPosX", at[0]),
            (c"DLSSG.CameraPosY", at[1]),
            (c"DLSSG.CameraPosZ", at[2]),
            (c"DLSSG.CameraUpX", up[0]),
            (c"DLSSG.CameraUpY", up[1]),
            (c"DLSSG.CameraUpZ", up[2]),
            (c"DLSSG.CameraRightX", right[0]),
            (c"DLSSG.CameraRightY", right[1]),
            (c"DLSSG.CameraRightZ", right[2]),
            (c"DLSSG.CameraFwdX", forward[0]),
            (c"DLSSG.CameraFwdY", forward[1]),
            (c"DLSSG.CameraFwdZ", forward[2]),
            (c"DLSSG.CameraNear", view.near),
            (c"DLSSG.CameraFar", view.far),
            (c"DLSSG.CameraFOV", view.fov),
            (c"DLSSG.CameraAspectRatio", view.aspect),
        ] {
            map.f32(name, value);
        }
        for (name, value) in [
            (c"DLSSG.MultiFrameCount", self.into.len() as u32),
            (c"DLSSG.ColorBuffersHDR", self.bright.into()),
            (c"DLSSG.DepthInverted", said.inverted.into()),
            (c"DLSSG.CameraMotionIncluded", 1),
            (c"DLSSG.NotRenderingGameFrames", 0),
            (c"DLSSG.OrthoProjection", 0),
            (c"DLSSG.MvecDilated", 0),
            (c"DLSSG.MvecJittered", said.vectors_jittered.into()),
            (c"DLSSG.MenuDetectionEnabled", 0),
            // (Not said, the library's log complains of it.)
            (c"DLSSG.BackbufferSubrectBaseX", 0),
            (c"DLSSG.BackbufferSubrectBaseY", 0),
            (c"DLSSG.BackbufferSubrectWidth", feature.of.size[0]),
            (c"DLSSG.BackbufferSubrectHeight", feature.of.size[1]),
            // (The engine's textures may be larger than what a frame uses.)
            (c"DLSSG.MVecsSubrectBaseX", 0),
            (c"DLSSG.MVecsSubrectBaseY", 0),
            (c"DLSSG.MVecsSubrectWidth", said.vectors_size[0]),
            (c"DLSSG.MVecsSubrectHeight", said.vectors_size[1]),
            (c"DLSSG.DepthSubrectBaseX", 0),
            (c"DLSSG.DepthSubrectBaseY", 0),
            (c"DLSSG.DepthSubrectWidth", said.render[0]),
            (c"DLSSG.DepthSubrectHeight", said.render[1]),
        ] {
            map.u32(name, value);
        }
        for (i, into) in self.into.iter().enumerate() {
            map.resource(c"DLSSG.OutputInterpolated", into.as_raw());
            map.u32(c"DLSSG.MultiFrameIndex", i as u32 + 1);
            map.u32(c"DLSSG.Reset", u32::from(self.reset && i == 0));
            // SAFETY: the caller's; the matrices live until the call returns.
            let went = unsafe { (ngx.evaluate)(list.as_raw(), feature.handle as *const c_void, map.0, std::ptr::null()) };
            if !well(went) {
                if went == INVALID_PARAMETER {
                    versions_differ();
                }
                return Err(format!("the library refuses a picture ({went:#x})"));
            }
        }
        Ok(())
    }
}

/// `NVSDK_NGX_Result_FAIL_InvalidParameter`, what a picture refused for models of two versions says.
const INVALID_PARAMETER: u32 = 0xBAD0_0005;

/// The version in a library's `VS_FIXEDFILEINFO`, by its signature.
fn file_version(file: &[u8]) -> Option<[u16; 4]> {
    let start = [0xFEEF_04BD_u32.to_le_bytes(), 0x0001_0000_u32.to_le_bytes()].concat();
    let at = file.windows(start.len()).position(|w| w == start)?;
    let word = |at: usize| Some(u32::from_le_bytes(file.get(at..at + 4)?.try_into().ok()?));
    let (most, least) = (word(at + 8)?, word(at + 12)?);
    Some([(most >> 16) as u16, most as u16, (least >> 16) as u16, least as u16])
}

/// Where the loaded library `name` lies, and its version; none: not loaded, or no version to be read.
fn loaded(name: &str) -> Option<(String, [u16; 4])> {
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::Foundation::FreeLibrary;
    use windows_sys::Win32::System::LibraryLoader::{GetModuleFileNameW, GetModuleHandleExW};
    let wide: Vec<u16> = name.encode_utf16().chain([0]).collect();
    let mut module = std::ptr::null_mut();
    // SAFETY: a name with an end and a place for the answer; the library is held while its path is read.
    if unsafe { GetModuleHandleExW(0, wide.as_ptr(), &mut module) } == 0 || module.is_null() {
        return None;
    }
    let mut path = [0u16; 1024];
    // SAFETY: the library held, and room for so many characters.
    let length = unsafe { GetModuleFileNameW(module, path.as_mut_ptr(), path.len() as u32) } as usize;
    // SAFETY: what GetModuleHandleExW took.
    unsafe { FreeLibrary(module) };
    let path = std::ffi::OsString::from_wide(path.get(..length).filter(|p| !p.is_empty() && p.len() < 1024)?);
    let version = file_version(&std::fs::read(&path).ok()?)?;
    Some((path.to_string_lossy().into_owned(), version))
}

/// What is said where the two models' versions differ; none where they are the same.
fn differ_text(sr: &(String, [u16; 4]), fg: &(String, [u16; 4])) -> Option<String> {
    let shown = |v: [u16; 4]| v.map(|n| n.to_string()).join(".");
    (sr.1 != fg.1).then(|| {
        format!(
            "DLSS frame generation: nvngx_dlss.dll ({} at {}) and nvngx_dlssg.dll ({} at {}) are of two versions, and the library refuses pictures \
             with models that differ (0xbad00005): put a pair of one version in one folder (beside the program, or the folder of DLSS's models)",
            shown(sr.1),
            sr.0,
            shown(fg.1),
            fg.0
        )
    })
}

/// A picture was refused for a parameter: whether the two models loaded are of two versions is looked at, said once for the run, and only
/// once both are loaded. From larp 37cd39fbb1 (#3782, by chefulano), GPL-3.0-or-later.
fn versions_differ() {
    static DONE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    static TRIES: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    use std::sync::atomic::Ordering::Relaxed;
    if DONE.load(Relaxed) || TRIES.fetch_add(1, Relaxed) >= 8 {
        return;
    }
    let (Some(sr), Some(fg)) = (loaded("nvngx_dlss.dll"), loaded("nvngx_dlssg.dll")) else { return };
    DONE.store(true, Relaxed);
    match differ_text(&sr, &fg) {
        Some(text) => tracing::warn!("{text}"),
        None => tracing::info!("DLSS frame generation: both models are {:?}; the refusal is not of their versions", sr.1),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_versions_of_two_models_are_read_and_compared() {
        let mut file = vec![0u8; 64];
        file.extend_from_slice(&0xFEEF_04BD_u32.to_le_bytes());
        file.extend_from_slice(&0x0001_0000_u32.to_le_bytes());
        file.extend_from_slice(&(310u32 << 16 | 4).to_le_bytes());
        file.extend_from_slice(&5u32.to_le_bytes());
        assert_eq!(file_version(&file), Some([310, 4, 0, 5]));
        assert_eq!(file_version(&file[..70]), None);
        let one = ("a\\nvngx_dlss.dll".to_owned(), [310, 4, 0, 5]);
        assert_eq!(differ_text(&one, &("b".into(), [310, 4, 0, 5])), None);
        let text = differ_text(&one, &("b".into(), [310, 2, 1, 0])).unwrap();
        assert!(text.contains("310.4.0.5") && text.contains("310.2.1.0"), "{text}");
    }
}
