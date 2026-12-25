// Indirect arguments made ones Direct3D runs, before ExecuteIndirect reads them (src/render/indirect.rs).
//
//   dxc -T cs_6_6 -E split -Fo indirect_split.dxil indirect.hlsl
//   dxc -T cs_6_6 -E guard -Fo indirect_guard.dxil indirect.hlsl
// (Windows SDK 10.0.26100, with dxil.dll beside dxc.exe so the result is signed.)
//
// `split`: a dispatch of a program that adds the number of its first group in x (the pack's group-base word) asks more groups in x than the
// 65,535 Direct3D runs in a dimension. Part i gets the groups from i * 65,535 on, at most 65,535; the renderer sets the word to i * 65,535 for
// it. Every group the console runs runs once. y and z stay: such a program reads x alone. A record with y or z past the limit, or x of all
// ones, is one nothing filled: every part runs nothing.
// `guard` (HUSTLER_INDIRECT_GUARD, for finding out): one record of any kind copied into the card's own memory as it is (`mode` 0) or with
// what Direct3D cannot run emptied (`mode` 1: a dispatch or mesh draw past its limits, a draw of all ones), and counted either way.
#define ROOT "RootConstants(num32BitConstants = 4, b0), SRV(t0), UAV(u0), UAV(u1)"

cbuffer Asked : register(b0) {
    uint parts; // split: part records to write
    uint kind;  // guard: 0 draw, 1 indexed, 2 dispatch, 3 mesh
    uint mode;  // guard: 0 count only, 1 empty what cannot run
    uint tag;   // the low word of the program's hash, for the log
};
ByteAddressBuffer record : register(t0);  // the title's record at its own address (on four bytes)
RWByteAddressBuffer made : register(u0);  // ours, in the scratch ring
// Counters: 0 splits past their parts, 4 their largest x, 8 the tag of one, 12 unfilled split records, 16 mesh records past the limits,
// 20 dispatch records past the limit, 24 draw records of all ones, 28 records guarded.
RWByteAddressBuffer told : register(u1);
static const uint MOST = 65535u;

[RootSignature(ROOT)]
[numthreads(16, 1, 1)]
void split(uint part : SV_GroupThreadID) {
    if (part >= parts)
        return;
    uint3 g = record.Load3(0);
    bool unfilled = g.y > MOST || g.z > MOST || g.x == 0xffffffffu;
    uint first = part * MOST;
    uint x = !unfilled && g.x > first ? min(g.x - first, MOST) : 0u;
    made.Store3(12u * part, uint3(x, g.y, g.z));
    if (part == 0) {
        uint was;
        if (unfilled) {
            told.InterlockedAdd(12, 1u, was);
        } else if (g.x > parts * MOST) {
            told.InterlockedAdd(0, 1u, was);
            told.InterlockedMax(4, g.x, was);
            told.InterlockedExchange(8, tag, was);
        }
    }
}

[RootSignature(ROOT)]
[numthreads(1, 1, 1)]
void guard() {
    uint words = kind == 1u ? 5u : kind == 0u ? 4u : 3u;
    // (Only the record's own bytes are read: it may end its buffer.)
    uint a[5] = { 0u, 0u, 0u, 0u, 0u };
    for (uint i = 0; i < words; i++)
        a[i] = record.Load(4u * i);
    uint was;
    told.InterlockedAdd(28, 1u, was);
    bool empty = false;
    if (kind >= 2u) {
        bool over = a[0] > MOST || a[1] > MOST || a[2] > MOST;
        // (A mesh draw runs 2^22 groups at most.)
        if (kind == 3u && !over)
            over = (uint64_t)a[0] * a[1] * a[2] > (1ull << 22);
        if (over) {
            told.InterlockedAdd(kind == 3u ? 16 : 20, 1u, was);
            told.InterlockedExchange(8, tag, was);
        }
        empty = over && mode == 1u;
    } else if (a[0] == 0xffffffffu) {
        told.InterlockedAdd(24, 1u, was);
        told.InterlockedExchange(8, tag, was);
        empty = mode == 1u;
    }
    // What runs nothing: no vertices or instances, or no groups.
    for (uint j = 0; j < words; j++)
        made.Store(4u * j, empty && j < (kind >= 2u ? 3u : 2u) ? 0u : a[j]);
}
