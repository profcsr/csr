// The kept water's surface laid over DLSS Ray Reconstruction's guides where it is in front of what the G-buffer holds (src/render/rr_water.rs).
//
//   dxc -T cs_6_0 -E main -Fo rr_water_lay.dxil rr_water_lay.hlsl
//
// The title draws water after its G-buffer: without this a pixel of water has the ground below it in the guides, or nothing, and keeps the
// noise of its reflections. Water has no colour of its own here (all of its light is mirrored or comes from below), what it mirrors head on
// is 0.02, its normal and roughness are its own. How far its mirrored light went is not known: nought, which the guides have where nobody
// traced. Depth is the larger the nearer. A texel of another turn than `turn` is another frame's and left out.
// After vodka v0.9.2 `rr/convert.rs` `water` (GPL-3.0-or-later; idea from larp-more-better's water guide).
cbuffer Constants : register(b0) {
    uint width;
    uint height;
    float nov;
    uint camera;
    float3 right;
    float scale_x;
    float3 up;
    float scale_y;
    float3 back;
    uint turn;
};
Texture2D<float4> water_in : register(t0);
Texture2D<float> water_depth_in : register(t1);
Texture2D<float> depth_in : register(t2);
RWTexture2D<float4> albedo_out : register(u0);
RWTexture2D<float4> specular_out : register(u1);
RWTexture2D<float4> normals_out : register(u2);
RWTexture2D<float> hit_out : register(u3);

// As guides.hlsl: x in the upper and y in the lower 12 bits of r | g << 8 | b << 16, each q / 2047.5 - 1, folded as an octahedron.
float3 oct24(float3 rgb) {
    uint3 b = (uint3)round(saturate(rgb) * 255.0);
    uint p = b.x | (b.y << 8) | (b.z << 16);
    float2 e = float2((float)((p >> 12) & 0xfff), (float)(p & 0xfff)) / 2047.5 - 1.0;
    float3 n = float3(e, 1.0 - abs(e.x) - abs(e.y));
    float t = saturate(-n.z);
    n.x -= n.x >= 0.0 ? t : -t;
    n.y -= n.y >= 0.0 ? t : -t;
    return n;
}

float3 EnvBRDFApprox2(float3 SpecularColor, float alpha, float NoV) {
    NoV = abs(NoV);
    float4 X;
    X.x = 1.f;
    X.y = NoV;
    X.z = NoV * NoV;
    X.w = NoV * X.z;
    float4 Y;
    Y.x = 1.f;
    Y.y = alpha;
    Y.z = alpha * alpha;
    Y.w = alpha * Y.z;
    float2x2 M1 = float2x2(0.99044f, -1.28514f, 1.29678f, -0.755907f);
    float3x3 M2 = float3x3(1.f, 2.92338f, 59.4188f, 20.3225f, -27.0302f, 222.592f, 121.563f, 626.13f, 316.627f);
    float2x2 M3 = float2x2(0.0365463f, 3.32707f, 9.0632f, -9.04756f);
    float3x3 M4 = float3x3(1.f, 3.59685f, -1.36772f, 9.04401f, -16.3174f, 9.22949f, 5.56589f, 19.7886f, -20.2123f);
    float bias = dot(mul(M1, X.xy), Y.xy) * rcp(dot(mul(M2, X.xyw), Y.xyw));
    float scale = dot(mul(M3, X.xy), Y.xy) * rcp(dot(mul(M4, X.xzw), Y.xyw));
    bias *= saturate(SpecularColor.g * 50);
    return mad(SpecularColor, max(0, scale), max(0, bias));
}

[numthreads(8, 8, 1)]
void main(uint3 id : SV_DispatchThreadID) {
    if (id.x >= width || id.y >= height) {
        return;
    }
    float4 texel = water_in[id.xy];
    uint bits = (uint)round(saturate(texel.a) * 255.0);
    uint gloss = bits & 63u;
    float depth = water_depth_in[id.xy];
    float behind = depth_in[id.xy];
    bool there = (bits >> 6) == (turn & 3u) && any(texel.rgb) && gloss != 0u && depth > 0.0 && depth <= 1.0;
    if (!there || !(behind >= 0.0 && depth >= behind * 0.999)) {
        return;
    }
    float3 n = oct24(texel.rgb);
    float length_squared = dot(n, n);
    n = length_squared > 1e-12 ? n * rsqrt(length_squared) : float3(0.0, 0.0, 1.0);
    float roughness = (float)gloss / 63.0;
    float n_dot_v = nov;
    if (camera != 0) {
        float2 ndc = float2(((float)id.x + 0.5) / width * 2.0 - 1.0, 1.0 - ((float)id.y + 0.5) / height * 2.0);
        float3 ray = normalize(ndc.x / scale_x * right + ndc.y / scale_y * up - back);
        n_dot_v = saturate(dot(n, -ray));
    }
    albedo_out[id.xy] = float4(0.0, 0.0, 0.0, 1.0);
    specular_out[id.xy] = float4(EnvBRDFApprox2(float3(0.02, 0.02, 0.02), roughness * roughness, n_dot_v), 1.0);
    normals_out[id.xy] = float4(n, roughness);
    hit_out[id.xy] = 0.0;
}
