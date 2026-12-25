// The engine's picture without the values no light has, for DLSS Ray Reconstruction's colour input (src/render/rr_color.rs).
//
//   dxc -T cs_6_0 -E main -Fo rr_color.dxil rr_color.hlsl
//
// A NaN, an infinity or a negative value stays in Ray Reconstruction's history and spreads: each of those is nought, and the rest at most
// 65000 (a half's range). Alpha is kept within 0 and 1 (1 where it is no number). After larp-more-better v0.8.1
// `crates/larp-gpu/src/dlss/mask_combine.rs` (`LARP_RR_SANITIZE_COLOR`), GPL-3.0-or-later.
cbuffer Constants : register(b0) {
    uint width;
    uint height;
};
Texture2D<float4> color_in : register(t0);
RWTexture2D<float4> color_out : register(u0);

float clean(float v) {
    return isfinite(v) && v > 0.0 ? min(v, 65000.0) : 0.0;
}

[numthreads(8, 8, 1)]
void main(uint3 id : SV_DispatchThreadID) {
    if (id.x >= width || id.y >= height) {
        return;
    }
    float4 c = color_in[id.xy];
    color_out[id.xy] = float4(clean(c.r), clean(c.g), clean(c.b), isfinite(c.a) ? saturate(c.a) : 1.0);
}
