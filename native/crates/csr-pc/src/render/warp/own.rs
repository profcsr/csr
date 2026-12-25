//! Frame Warp on any card: the picture turned by a program of ours (`shaders/warp_own.hlsl`) where NVIDIA's `nvngx_latewarp.dll` cannot be had
//! (no RTX card, no DLSS, or no copy of the library). Off with the row `frame_warp` like the library's; `LARP_FRAME_WARP_OWN` says when it is used:
//! `auto` (the default) only where the library is not, `1` always (also on an RTX card with the library, to compare), `0` never.
//!
//! It turns the picture about the camera's eye, which is exact for a turn of the camera and the same at every depth, so it needs neither the
//! depth nor the engine's motion: a third-person camera that swings about the player is turned about its eye too. It turns only the pictures the
//! engine shows by itself; with frame generation on it stands aside (the pictures between are the generator's). The interface is laid over it
//! afterwards and does not move.
//!
//! After larp-more-better v0.6.0's own Frame Warp mode (`crates/larp-gpu/src/framewarp.rs` + `framewarp.hlsl`, source 58cf4da,
//! GPL-3.0-or-later), as our earlier larp 155x carried it (pure-rotation pass and mirrored, softened edges; its depth splat for first person is
//! not part of this).
use windows::Win32::Graphics::Direct3D12::*;

use super::super::generate::{Lie, View, turn};
use super::super::passes::{self, Pass};
use super::{FIELD_WORDS, Keeps, Picture, field_words};

const _: () = assert!(FIELD_WORDS == 35, "warp_own.hlsl reads warp_field.hlsl's words");

const PROGRAM: &[u8] = include_bytes!("../../../shaders/warp_own.dxil");

/// When the program of ours turns the pictures.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum When {
    /// Where the library cannot be had.
    Instead,
    Always,
    Never,
}

/// What `LARP_FRAME_WARP_OWN` says.
pub(super) fn when(value: Option<&str>) -> When {
    match value.map(|v| v.trim().to_ascii_lowercase()).as_deref() {
        Some("1" | "on" | "always" | "yes" | "true") => When::Always,
        Some("0" | "off" | "never" | "no" | "false") => When::Never,
        _ => When::Instead,
    }
}

pub(super) fn asked_when() -> When {
    static WHEN: std::sync::OnceLock<When> = std::sync::OnceLock::new();
    *WHEN.get_or_init(|| when(std::env::var("LARP_FRAME_WARP_OWN").ok().as_deref()))
}

/// Ours for pictures of one size and format, at home between lists.
#[derive(Default)]
pub(super) struct Own {
    pass: Option<Pass>,
    output: Option<(ID3D12Resource, [u32; 2], windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT)>,
}

impl Own {
    /// Records `picture` turned from `drawn` to `to` (about its eye) into `into`, which has its size and format and is at home. Whether it did: not where
    /// the turn cannot be said at every place of the picture (a corner behind the camera).
    pub(super) fn turned(
        &mut self,
        device: &ID3D12Device,
        list: &ID3D12GraphicsCommandList7,
        picture: Picture,
        drawn: &View,
        to: &View,
        into: &ID3D12Resource,
        keeps: &mut Keeps,
    ) -> Result<bool, String> {
        let Some(words) = field_words(drawn, to, picture.size) else { return Ok(false) };
        if self.pass.is_none() {
            self.pass = Some(Pass::new(device, PROGRAM, FIELD_WORDS as u32, 1, 1)?);
        }
        if self.output.as_ref().is_none_or(|o| (o.1, o.2) != (picture.size, picture.format)) {
            // (In the format a program writes; it is copied into one of the picture's own.)
            self.output = Some((passes::texture(device, picture.size, passes::plain(picture.format))?, picture.size, picture.format));
        }
        let (Some(pass), Some((output, ..))) = (&mut self.pass, &self.output) else { return Err("nothing is made".into()) };
        keeps.push(Box::new(output.clone()));
        let format = passes::plain(picture.format);
        // SAFETY: an open list of ours; the picture is at home, and all that it names is kept until it has run.
        unsafe {
            turn(list, &[picture.texture], Lie::Home, Lie::Read);
            turn(list, &[output], Lie::Home, Lie::Written);
            pass.run(device, list, &words, &[Some((picture.texture, format))], &[(output, format)], picture.size.map(|n| n.div_ceil(8)));
            turn(list, &[picture.texture], Lie::Read, Lie::Home);
            turn(list, &[output], Lie::Written, Lie::Home);
            // (Copied from where it is at home, as the library's output is.)
            turn(list, &[into], Lie::Home, Lie::CopiedInto);
            list.CopyResource(into, output);
            turn(list, &[into], Lie::CopiedInto, Lie::Home);
        }
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_used_where_the_library_is_not_unless_said_otherwise() {
        for (said, is) in [(None, When::Instead), (Some("auto"), When::Instead), (Some("bad"), When::Instead), (Some(" 1 "), When::Always), (Some("ALWAYS"), When::Always), (Some("0"), When::Never), (Some("off"), When::Never)] {
            assert_eq!(when(said), is, "{said:?}");
        }
    }

    /// Our program turns a picture as far as the library does (`the_library_turns_a_picture`), and the strip that comes into view is not black.
    #[test]
    fn our_program_turns_a_picture() {
        use super::super::super::generate;
        use super::super::tests::test_view;
        use crate::render::testgpu::{Gpu, committed};
        use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_R10G10B10A2_UNORM;
        let Some(gpu) = Gpu::get() else { return };
        const SIZE: [u32; 2] = [1280, 720];
        const PITCH: u32 = 1280 * 4;
        const AT: [f64; 3] = [4200.0, -3000.0, 23.0];
        let format = DXGI_FORMAT_R10G10B10A2_UNORM;
        let texture = || generate::texture(&gpu.device, &generate::plain(SIZE, format, D3D12_RESOURCE_FLAG_NONE)).unwrap();
        let buffer = committed(&gpu.device, D3D12_HEAP_TYPE_DEFAULT, u64::from(PITCH) * 720, D3D12_RESOURCE_FLAG_NONE);
        // Red grows to the right, green downwards.
        let (picture, into) = (texture(), texture());
        let rows: Vec<u8> = (0..720u32).flat_map(|y| (0..1280u32).map(move |x| (x, y))).flat_map(|(x, y)| ((100 + x / 2) | (100 + y) << 10 | 3 << 30).to_le_bytes()).collect();
        gpu.write_buffer(&buffer, 0, &rows);
        gpu.copy_rows(&picture, &buffer, format, SIZE, PITCH, true);
        let view = test_view(AT, 0.0, 0.0);
        let mut own = Own::default();
        let mut keeps = Keeps::new();
        let mut said = Ok(false);
        let from = Picture { texture: &picture, size: SIZE, format };
        gpu.run(|l| said = own.turned(&gpu.device, l, from, &view, &test_view(AT, 1f64.to_radians(), 0.0), &into, &mut keeps));
        assert_eq!(said, Ok(true));
        gpu.copy_rows(&into, &buffer, format, SIZE, PITCH, false);
        let bytes = gpu.read_buffer(&buffer, 0, u64::from(PITCH) * 720);
        let at = |x: usize, y: usize| {
            let p = (y * 1280 + x) * 4;
            let v = u32::from_le_bytes(bytes[p..p + 4].try_into().unwrap());
            [v & 1023, v >> 10 & 1023]
        };
        // Turned to the right by 1 degree: 11 pixels further to the left.
        let [red, green] = at(640, 360);
        assert!((424..=427).contains(&red) && (458..=462).contains(&green), "{red},{green}");
        assert!(at(1278, 360)[0] > 700, "{:?}", at(1278, 360));
        // Not turned at all: as it was drawn.
        gpu.run(|l| said = own.turned(&gpu.device, l, from, &view, &view, &into, &mut keeps));
        assert_eq!(said, Ok(true));
        gpu.copy_rows(&into, &buffer, format, SIZE, PITCH, false);
        assert_eq!(gpu.read_buffer(&buffer, 0, u64::from(PITCH) * 720), rows);
        let said = gpu.complaints();
        assert!(said.is_empty(), "{}", said.join(" | "));
    }
}
