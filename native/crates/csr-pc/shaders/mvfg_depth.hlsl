// mvfg_depth.hlsl - the engine's depth on the motion grid, for render/mvfg.rs (ported from larp's SCALE_DEPTH_SOURCE). Built with:
//   dxc -T cs_6_0 -E main -Fo mvfg_depth.dxil mvfg_depth.hlsl
// Where the motion vectors are at the window's size, depth and motion are loaded at the same integer places, so depth is
// mapped to that grid once, before both the generation and the history copy; point loads keep its edges.
cbuffer Sizes : register(b0) { uint2 grid; uint2 depthSize; };
Texture2D<float> depth : register(t0);
RWTexture2D<float> scaled : register(u0);
[numthreads(8, 8, 1)] void main(uint3 id : SV_DispatchThreadID)
{
    if (any(id.xy >= grid)) return;
    uint2 q = ((2u * id.xy + 1u) * depthSize) / (2u * grid);
    scaled[id.xy] = depth.Load(int3(q, 0));
}
