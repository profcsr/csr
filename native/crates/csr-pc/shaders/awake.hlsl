// The card kept awake while the title draws next to nothing (src/render/awake.rs): one wave of an integer loop into a buffer of ours, which
// nothing reads. After XEL's gpu_awake heartbeat (Prime1997/xel, GPL-3.0-or-later), as larp 155x ran it.
// Compiled: dxc -T cs_6_0 -E main -Fo awake.dxil awake.hlsl
RWByteAddressBuffer dst : register(u0);

[numthreads(64, 1, 1)]
void main(uint3 id : SV_DispatchThreadID) {
    uint x = id.x ^ 0x9e3779b9u;
    [loop]
    for (uint i = 0u; i < 400000u; ++i)
        x = x * 1664525u + 1013904223u;
    dst.Store(id.x * 4u, x);
}
