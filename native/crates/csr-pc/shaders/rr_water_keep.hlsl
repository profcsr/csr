// The water's surface and depth as the title's water ray prepass read them, kept for DLSS Ray Reconstruction's guides (src/render/rr_water.rs).
//
//   dxc -T cs_6_0 -E main -Fo rr_water_keep.dxil rr_water_keep.hlsl
//
// The surface has the water's normal packed as the G-buffer's in rgb and its roughness in the low six bits of alpha; the two above them are
// the turn this copy is of, which the guides compare with theirs. After vodka v0.9.2 `rr/convert.rs` `keep_water` (GPL-3.0-or-later).
cbuffer Constants : register(b0) {
    uint width;
    uint height;
    uint turn;
};
Texture2D<float4> surface_in : register(t0);
Texture2D<float> depth_in : register(t1);
RWTexture2D<unorm float4> surface_out : register(u0);
RWTexture2D<float> depth_out : register(u1);

[numthreads(8, 8, 1)]
void main(uint3 id : SV_DispatchThreadID) {
    if (id.x >= width || id.y >= height) {
        return;
    }
    float4 texel = surface_in[id.xy];
    uint gloss = (uint)round(saturate(texel.a) * 255.0) & 63u;
    surface_out[id.xy] = float4(texel.rgb, (float)(((turn & 3u) << 6) | gloss) / 255.0);
    depth_out[id.xy] = depth_in[id.xy];
}
