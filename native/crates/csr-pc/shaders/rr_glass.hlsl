// The engine's reactive mask with its transparency mask (car glass, windows) in it, for DLSS Ray Reconstruction's bias input
// (src/render/rr_glass.rs).
//
//   dxc -T cs_6_0 -E main -Fo rr_glass.dxil rr_glass.hlsl
//
// Ray Reconstruction reads the bias mask and not the transparency mask: without glass in it, what is behind glass keeps the history of what
// the glass mirrored (red and salmon blotches). Each pixel has the larger of the two. After vodka v0.9.2 `rr/convert.rs` (`LARP_DLSS_MASK_COMBINE`,
// #4265 by Finesse9x, after tequila 531b151), GPL-3.0-or-later.
cbuffer Constants : register(b0) {
    uint width;
    uint height;
};
Texture2D<float> reactive_in : register(t0);
Texture2D<float> transparency_in : register(t1);
RWTexture2D<unorm float> bias_out : register(u0);

[numthreads(8, 8, 1)]
void main(uint3 id : SV_DispatchThreadID) {
    if (id.x >= width || id.y >= height) {
        return;
    }
    bias_out[id.xy] = max(saturate(reactive_in[id.xy]), saturate(transparency_in[id.xy]));
}
