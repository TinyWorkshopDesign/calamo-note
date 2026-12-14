// Shader source compiled at runtime (device.makeLibrary(source:)) so the build
// does not need Xcode's separately downloaded Metal toolchain.
let inkShaderSource = """
#include <metal_stdlib>
using namespace metal;

// One instance per round-capped tapered segment. Must match GPUSegment in MetalInkView.swift.
struct Segment {
    float2 p0;
    float2 p1;
    float r0;
    float r1;
    float4 color;
};

struct SegmentVOut {
    float4 position [[position]];
    float2 px;
    float2 p0 [[flat]];
    float2 p1 [[flat]];
    float r0 [[flat]];
    float r1 [[flat]];
    float4 color [[flat]];
};

// Positions and radii are in pixels, origin top-left. A 4-vertex triangle strip
// covers the segment's capsule plus one pixel for antialiasing.
vertex SegmentVOut segment_vertex(uint vid [[vertex_id]],
                                  uint iid [[instance_id]],
                                  const device Segment *segments [[buffer(0)]],
                                  constant float2 &viewport [[buffer(1)]]) {
    Segment s = segments[iid];
    float2 d = s.p1 - s.p0;
    float len = length(d);
    float2 dir = len > 1e-4 ? d / len : float2(1, 0);
    float2 nrm = float2(-dir.y, dir.x);
    float R = max(s.r0, s.r1) + 1.0;
    float along = (vid & 1) ? 1.0 : -1.0;
    float across = (vid & 2) ? 1.0 : -1.0;
    float2 base = along < 0 ? s.p0 - dir * R : s.p1 + dir * R;
    float2 px = base + nrm * (across * R);

    SegmentVOut o;
    o.position = float4(px.x / viewport.x * 2.0 - 1.0, 1.0 - px.y / viewport.y * 2.0, 0, 1);
    o.px = px;
    o.p0 = s.p0;
    o.p1 = s.p1;
    o.r0 = s.r0;
    o.r1 = s.r1;
    o.color = s.color;
    return o;
}

// Distance to the segment with a radius interpolated along it; one pixel of antialiasing.
fragment float4 segment_fragment(SegmentVOut in [[stage_in]]) {
    float2 pa = in.px - in.p0;
    float2 ba = in.p1 - in.p0;
    float h = clamp(dot(pa, ba) / max(dot(ba, ba), 1e-6), 0.0, 1.0);
    float d = length(pa - ba * h);
    float r = mix(in.r0, in.r1, h);
    float a = clamp(r - d + 0.5, 0.0, 1.0);
    if (a <= 0.0) {
        discard_fragment();
    }
    return float4(in.color.rgb, in.color.a * a);
}
"""
