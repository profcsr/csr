// AMD FSR Ray Regeneration's two passes of ours around AMD's denoiser (src/render/rayregen.rs, rayregen_pass.rs): the prepass makes the
// denoiser's inputs of what FSR is handed and of Ray Reconstruction's guides (rr.rs), the compose pass puts the denoised signals back together.
//
//   dxc -T cs_6_0 -E prepass -Fo rayregen_prepass.dxil rayregen.hlsl
//   dxc -T cs_6_0 -E compose -Fo rayregen_compose.dxil rayregen.hlsl
// (Windows SDK 10.0.26100, with dxil.dll beside dxc.exe so the result is signed.)
//
// The split, its floors and the residual carried around the denoiser are adapted from Rselless/ray-regen-bridge (fsrd_prepass.hlsl,
// fsrd_compose.hlsl, fsrd_common.hlsli) and 7ROBE/OptiScaler (FSRDInputConv.hlsl), GPL-3.0; the octahedral encoding is AMD's (FSR SDK
// manual, Denoising), its ties on an axis folded as AMD's decoder reads them. From larp picks110 9c0acbbe0a (rayregen/pass.rs).
// rayregen_pass.rs mirrors this arithmetic in Rust for its tests: keep the two alike.

cbuffer Constants : register(b0) {
    uint width;
    uint height;
    // bit 0: a previous camera; bit 1: an exposure texture; bit 2: a reactive mask
    uint flags;
    // 0 by albedo, 1 all specular, 2 by roughness
    uint split_mode;
    // linear depth = depth_scale / (depth + depth_bias), from the camera's projection
    float depth_scale;
    float depth_bias;
    float pre_exposure;
    float diffuse_hit;
    // the engine's vectors to PreviousUV - CurrentUV; a render pixel to a vector texel
    float2 mv_scale;
    float2 mv_texel;
    float bypass_gain;
    float static_mv_error;
    float far_bound;
    float specular_hit;
    float3 camera_right;
    float projection_x;
    float3 camera_up;
    float projection_y;
    float3 camera_forward;
    float padding0;
    float3 prev_right;
    float prev_projection_x;
    float3 prev_up;
    float prev_projection_y;
    float3 prev_forward;
    float padding1;
    // PreviousPosition - CurrentPosition, in the world
    float3 position_delta;
    float padding2;
};

static const float3 LUMA = float3(0.2126, 0.7152, 0.0722);
static const float MIN_ALBEDO = 0.02;
static const float MIN_TOTAL_ALBEDO = 0.004;
static const float MAX_HALF = 65000.0;

// The exposure-normalised units the signals are in: colour / preExposure * exposure.
float signal_scale(float exposure) {
    float e = ((flags & 2u) != 0u && isfinite(exposure) && exposure > 0.0) ? exposure : 1.0;
    return e / pre_exposure;
}

// What a texel's signals are divided by (prepass) and multiplied by (compose), and the diffuse share of its albedo; false: the texel keeps
// the engine's colour.
bool modulation(float3 diffuse_albedo, float3 specular_albedo, out float3 dmod, out float3 smod, out float ratio) {
    dmod = max(diffuse_albedo, MIN_ALBEDO);
    smod = split_mode == 0u ? max(specular_albedo, MIN_ALBEDO) : max(diffuse_albedo + specular_albedo, MIN_ALBEDO);
    float ld = dot(diffuse_albedo, LUMA);
    float ls = dot(specular_albedo, LUMA);
    ratio = 0.0;
    if (!(ld + ls >= MIN_TOTAL_ALBEDO)) {
        return false;
    }
    ratio = saturate(ld / (ld + ls));
    return true;
}

// The share of the colour handed to the diffuse signal.
float diffuse_weight(float ratio, float roughness) {
    if (split_mode == 1u) {
        return 0.0;
    }
    if (split_mode == 2u) {
        return ratio * smoothstep(0.15, 0.6, roughness);
    }
    return ratio;
}

Texture2D<float4> colour_in : register(t0);
Texture2D<float> depth_in : register(t1);
Texture2D<float4> vectors_in : register(t2);
Texture2D<float4> reactive_in : register(t3);
Texture2D<float4> exposure_in : register(t4);
Texture2D<float4> albedo_in : register(t5);
Texture2D<float4> specular_in : register(t6);
Texture2D<float4> normal_in : register(t7);
Texture2D<float> hit_in : register(t8);
RWTexture2D<float> depth_out : register(u0);
RWTexture2D<float4> motion_out : register(u1);
RWTexture2D<float4> normals_out : register(u2);
RWTexture2D<float4> diffuse_out : register(u3);
RWTexture2D<float4> specular_out : register(u4);
RWTexture2D<float4> bypass_out : register(u5);

// AMD's NormalToOctahedronUv: [0, 1]. Its sign() is 0 on an axis, which below the equator folds such a normal onto the wrong one (straight
// down came back straight up): ties go to +1, as the decoder's fold reads them.
float2 oct_encode(float3 n) {
    n.xy /= abs(n.x) + abs(n.y) + abs(n.z);
    float2 k = float2(n.x >= 0.0 ? 1.0 : -1.0, n.y >= 0.0 ? 1.0 : -1.0);
    if (n.z < 0.0) {
        n.xy = (1.0 - abs(n.yx)) * k;
    }
    return n.xy * 0.5 + 0.5;
}

[numthreads(8, 8, 1)]
void prepass(uint3 id : SV_DispatchThreadID) {
    if (id.x >= width || id.y >= height) {
        return;
    }
    float4 colour = colour_in[id.xy];
    float z = depth_scale / (depth_in[id.xy] + depth_bias);
    bool sky = !isfinite(z) || !(z > 0.0) || z >= far_bound;
    float2 uv = (float2(id.xy) + 0.5) / float2(width, height);

    uint vw, vh;
    vectors_in.GetDimensions(vw, vh);
    int2 vt = clamp(int2(floor((float2(id.xy) + 0.5) * mv_texel)), int2(0, 0), int2(int(vw) - 1, int(vh) - 1));
    float2 mv = vectors_in.Load(int3(vt, 0)).xy * mv_scale;
    if (!all(isfinite(mv))) {
        mv = 0.0;
    }
    // The depth delta of the point as still geometry seen by the previous camera; one that moves (its vector off the still one) gets 0.
    float delta = 0.0;
    if (!sky && (flags & 1u) != 0u) {
        float2 ndc = float2(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0);
        float3 offset = (ndc.x / projection_x * z) * camera_right + (ndc.y / projection_y * z) * camera_up + z * camera_forward;
        float3 seen = offset - position_delta;
        float pz = dot(seen, prev_forward);
        if (pz > 1e-4) {
            float2 pndc = float2(dot(seen, prev_right) * prev_projection_x, dot(seen, prev_up) * prev_projection_y) / pz;
            float2 puv = float2(pndc.x * 0.5 + 0.5, 0.5 - pndc.y * 0.5);
            if (length((puv - uv) - mv) <= static_mv_error) {
                delta = pz - z;
            }
        }
    }
    motion_out[id.xy] = float4(mv, delta, 0.0);

    float4 nr = normal_in[id.xy];
    float len = length(nr.xyz);
    float3 n = len > 1e-5 ? nr.xyz / len : -camera_forward;
    float rough = saturate(nr.w);
    normals_out[id.xy] = float4(oct_encode(n), rough, 0.0);
    depth_out[id.xy] = sky ? 0.0 : z;

    // The guides' hit distance: 0 where none was found (`specular_hit` then), 65504 for the sky.
    float spec_hit = hit_in[id.xy];
    if (!isfinite(spec_hit) || !(spec_hit > 0.0) || spec_hit >= MAX_HALF) {
        spec_hit = specular_hit;
    }
    float3 diffuse_albedo = max(albedo_in[id.xy].rgb, 0.0);
    float3 specular_albedo = max(specular_in[id.xy].rgb, 0.0);
    float3 dmod, smod;
    float ratio;
    bool usable = !sky && len > 1e-5 && all(isfinite(colour.rgb)) && all(isfinite(diffuse_albedo)) && all(isfinite(specular_albedo))
        && modulation(diffuse_albedo, specular_albedo, dmod, smod, ratio);
    if (!usable) {
        diffuse_out[id.xy] = float4(0.0, 0.0, 0.0, diffuse_hit);
        specular_out[id.xy] = float4(0.0, 0.0, 0.0, spec_hit);
        bypass_out[id.xy] = float4(colour.rgb, 1.0);
        return;
    }
    float s = signal_scale(exposure_in.Load(int3(0, 0, 0)).r);
    float beta = (flags & 4u) != 0u ? saturate(reactive_in[id.xy].r * bypass_gain) : 0.0;
    if (!isfinite(beta)) {
        beta = 0.0;
    }
    float3 handed = max(colour.rgb, 0.0) * (1.0 - beta);
    float3 radiance = handed * s;
    float wd = diffuse_weight(ratio, rough);
    float3 ld = min(radiance * wd / dmod, MAX_HALF);
    float3 ls = min(radiance * (1.0 - wd) / smod, MAX_HALF);
    float3 residual = max(radiance - (ld * dmod + ls * smod), 0.0);
    diffuse_out[id.xy] = float4(ld, diffuse_hit);
    specular_out[id.xy] = float4(ls, spec_hit);
    bypass_out[id.xy] = float4(colour.rgb - handed + residual / s, 0.0);
}

Texture2D<float4> diffuse_denoised : register(t0);
Texture2D<float4> specular_denoised : register(t1);
Texture2D<float4> bypass_in : register(t2);
Texture2D<float4> colour_again : register(t3);
Texture2D<float4> exposure_again : register(t4);
Texture2D<float4> albedo_again : register(t5);
Texture2D<float4> specular_again : register(t6);
RWTexture2D<float4> composed_out : register(u0);

[numthreads(8, 8, 1)]
void compose(uint3 id : SV_DispatchThreadID) {
    if (id.x >= width || id.y >= height) {
        return;
    }
    float4 bypass = bypass_in[id.xy];
    if (bypass.a > 0.5) {
        composed_out[id.xy] = float4(bypass.rgb, 1.0);
        return;
    }
    float3 dmod, smod;
    float ratio;
    modulation(max(albedo_again[id.xy].rgb, 0.0), max(specular_again[id.xy].rgb, 0.0), dmod, smod, ratio);
    float3 d = diffuse_denoised[id.xy].rgb;
    float3 sp = specular_denoised[id.xy].rgb;
    float3 composed = (max(d, 0.0) * dmod + max(sp, 0.0) * smod) / signal_scale(exposure_again.Load(int3(0, 0, 0)).r) + bypass.rgb;
    // A texel the denoiser gave nothing usable for keeps the engine's colour.
    composed_out[id.xy] = all(isfinite(composed)) ? float4(composed, 1.0) : float4(colour_again[id.xy].rgb, 1.0);
}
