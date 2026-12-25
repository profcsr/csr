// Frame Warp by a program of ours, for cards without NVIDIA's library: a picture turned about the camera's eye, which takes every place of it to
// another at any depth. A strip the turn brings into view is the picture mirrored at its edge, softened the further it lies beyond it.
// Compiled: dxc -T cs_6_0 -E main -Fo warp_own.dxil warp_own.hlsl
// After larp-more-better v0.6.0's framewarp.hlsl (CS_WarpPureRotationAndComposite, MirrorBokeh; source 58cf4da, GPL-3.0), as larp 155x ran it.
cbuffer Turn : register(b0) {
    // The words of warp_field.hlsl's: where a place of the turned picture was drawn, and the other way (unused here).
    row_major float4x4 turned_to_drawn;
    row_major float4x4 drawn_to_turned;
    uint2 size;
    uint still;
};
Texture2D<float4> picture : register(t0);
RWTexture2D<float4> shown : register(u0);
SamplerState linear_clamp : register(s0);

float2 mirrored(float2 uv) {
    return 1.0 - abs(frac(uv * 0.5) * 2.0 - 1.0);
}

// Beyond the edge: the picture mirrored there, blurred by as much as it lies beyond.
float3 beyond(float2 raw) {
    float2 edge = saturate(raw);
    float over = max(abs(raw - edge).x, abs(raw - edge).y);
    float blend = smoothstep(0.0, 0.03, over);
    float2 uv = lerp(edge, mirrored(raw), blend);
    float2 radius = clamp(over * 0.65 * float(size.y), 2.0, 64.0) / float2(size);
    float3 blurred = 0.0;
    [unroll] for (int y = -1; y <= 1; ++y) {
        [unroll] for (int x = -1; x <= 1; ++x) {
            float weight = (x == 0 ? 2.0 : 1.0) * (y == 0 ? 2.0 : 1.0) / 16.0;
            blurred += weight * picture.SampleLevel(linear_clamp, mirrored(uv + float2(x, y) * radius), 0).rgb;
        }
    }
    return lerp(picture.SampleLevel(linear_clamp, edge, 0).rgb, blurred, blend);
}

[numthreads(8, 8, 1)]
void main(uint3 id : SV_DispatchThreadID) {
    if (any(id.xy >= size))
        return;
    if (still != 0) {
        shown[id.xy] = picture.Load(int3(id.xy, 0));
        return;
    }
    float2 uv = (float2(id.xy) + 0.5) / float2(size);
    float4 clip = mul(float4(uv.x * 2 - 1, 1 - uv.y * 2, 0, 1), turned_to_drawn);
    float2 from = (clip.xy / clip.w) * float2(0.5, -0.5) + 0.5;
    float4 there = picture.SampleLevel(linear_clamp, saturate(from), 0);
    if (all(from >= 0.0) && all(from <= 1.0))
        shown[id.xy] = there;
    else
        shown[id.xy] = float4(beyond(from), there.a);
}
