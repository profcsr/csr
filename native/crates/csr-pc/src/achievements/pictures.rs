//! The page's pictures, one an achievement, and what lies behind them, read from the player's folder
//! (`%LOCALAPPDATA%\csr\Achievements\icons\<number>.png`, `background.png` beside it). Windows decodes them. (An earlier fork's `achievements/icons.rs`, GPL-3.0-or-later; see NOTICE.md.)

use std::path::Path;

/// Pixels a side, as decoded.
pub(super) const SIZE: u32 = crate::panels::awards::ICON_SIDE;

/// The pictures, by index (id - 1), from the folder.
pub(super) fn load() -> Vec<Option<Vec<u8>>> {
    let folder = super::file().map(|f| f.with_file_name("icons"));
    let mut found = 0;
    let icons: Vec<Option<Vec<u8>>> = (0..super::WORTH.len())
        .map(|i| {
            let path = folder.as_ref().map(|folder| folder.join(format!("{}.png", i + 1)));
            let picture = path.filter(|path| path.is_file()).and_then(|path| decode(&path).ok());
            found += usize::from(picture.is_some());
            picture
        })
        .collect();
    tracing::info!("achievements: {found} pictures");
    icons
}

/// The page's background, as width, height and BGR pixels, from the file.
pub(super) fn background() -> Option<(u32, u32, Vec<u8>)> {
    let path = super::file().map(|f| f.with_file_name("background.png"));
    let picture = path.filter(|path| path.is_file()).and_then(|path| decode_sized(&path, None).ok());
    let Some((w, h, bgra)) = picture else {
        tracing::info!("achievements: no background picture (a gradient instead)");
        return None;
    };
    tracing::info!("achievements: a background of {w}x{h}");
    Some((w, h, bgra.chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]).collect()))
}

fn decode(path: &Path) -> Result<Vec<u8>, windows::core::Error> {
    decode_sized(path, Some(SIZE)).map(|(_, _, px)| px)
}

/// Straight-alpha BGRA, scaled to `side` square when given, else at its own size
/// (at most 4096 a side).
fn decode_sized(path: &Path, side: Option<u32>) -> windows::core::Result<(u32, u32, Vec<u8>)> {
    use windows::Win32::Foundation::GENERIC_READ;
    use windows::Win32::Graphics::Imaging::{
        CLSID_WICImagingFactory, GUID_WICPixelFormat32bppBGRA, GUID_WICPixelFormat32bppPBGRA, IWICBitmapSource,
        IWICImagingFactory, IWICPalette, WICBitmapDitherTypeNone, WICBitmapInterpolationModeFant,
        WICBitmapPaletteTypeCustom, WICDecodeMetadataCacheOnDemand,
    };
    use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx};
    use windows::core::{Interface, PCWSTR};
    // SAFETY: COM calls on this thread; the path outlives the decoder,
    // which is dropped before they are.
    unsafe {
        // Already initialised another way is fine too.
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let factory: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let decoder = {
            use std::os::windows::ffi::OsStrExt;
            let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
            factory.CreateDecoderFromFilename(PCWSTR(wide.as_ptr()), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand)?
        };
        let frame = decoder.GetFrame(0)?;
        // Scaled premultiplied, so edges do not pick up the colour behind clear pixels.
        let to_pre = factory.CreateFormatConverter()?;
        to_pre.Initialize(&frame, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None::<&IWICPalette>, 0.0, WICBitmapPaletteTypeCustom)?;
        let (mut w, mut h) = (0u32, 0u32);
        frame.GetSize(&mut w, &mut h)?;
        let (w, h) = side.map_or((w, h), |s| (s, s));
        if w == 0 || h == 0 || w > 4096 || h > 4096 {
            return Err(windows::core::Error::from(windows::Win32::Foundation::E_INVALIDARG));
        }
        let scaler = factory.CreateBitmapScaler()?;
        scaler.Initialize(&to_pre, w, h, WICBitmapInterpolationModeFant)?;
        let to_straight = factory.CreateFormatConverter()?;
        to_straight.Initialize(&scaler, &GUID_WICPixelFormat32bppBGRA, WICBitmapDitherTypeNone, None::<&IWICPalette>, 0.0, WICBitmapPaletteTypeCustom)?;
        let source: IWICBitmapSource = to_straight.cast()?;
        let mut pixels = vec![0u8; (w * h * 4) as usize];
        source.CopyPixels(std::ptr::null(), w * 4, &mut pixels)?;
        Ok((w, h, pixels))
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_picture_is_decoded_to_the_size_asked_for() {
        // Two texels, red and half clear blue.
        const PNG: &[u8] = &[137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 2, 0, 0, 0, 1, 8, 6, 0, 0, 0, 244, 34, 127, 138, 0, 0, 0, 14, 73, 68, 65, 84, 120, 156, 99, 248, 207, 192, 0, 66, 13, 0, 15, 122, 3, 126, 119, 233, 127, 151, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130];
        let folder = std::env::temp_dir().join(format!("hustler-pictures-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let (picture, none) = (folder.join("1.png"), folder.join("2.png"));
        std::fs::write(&picture, PNG).unwrap();
        std::fs::write(&none, b"no picture").unwrap();
        let (w, h, px) = super::decode_sized(&picture, None).expect("decodes");
        assert_eq!((w, h, px), (2, 1, vec![0, 0, 255, 255, 255, 0, 0, 128]));
        assert_eq!(super::decode(&picture).expect("decodes").len(), (super::SIZE * super::SIZE * 4) as usize);
        assert!(super::decode(&none).is_err());
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
