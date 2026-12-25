// Compiled at run time with D3DCompile. One full-screen triangle; the pixel shaders differ.
cbuffer Params : register(b0) {
    float4 view;   // output size, source size (pixels)
    float4 tone;   // hue (radians), saturation, brightness, contrast
    float4 anim;   // seconds, unused
};
Texture2D picture : register(t0);
SamplerState linear_clamp : register(s0);

struct V { float4 pos : SV_Position; float2 uv : TEXCOORD0; };

V vs(uint i : SV_VertexID) {
    V o;
    o.uv = float2((i << 1) & 2, i & 2);
    o.pos = float4(o.uv * float2(2, -2) + float2(-1, 1), 0, 1);
    return o;
}

float3 adjust(float3 c) {
    // Hue rotation about the grey axis (Rodrigues' formula).
    const float3 k = float3(0.57735, 0.57735, 0.57735);
    float s, co;
    sincos(tone.x, s, co);
    c = c * co + cross(k, c) * s + k * dot(k, c) * (1 - co);
    c = lerp(dot(c, float3(0.2126, 0.7152, 0.0722)).xxx, c, tone.y);
    c = (c - 0.5) * tone.w + 0.5;
    return saturate(c * tone.z);
}

// Fills the output and crops what does not fit, like CSS `cover`.
float4 ps_picture(V i) : SV_Target {
    float out_ratio = view.x / view.y, src_ratio = view.z / view.w;
    float2 k = out_ratio > src_ratio ? float2(1, src_ratio / out_ratio) : float2(out_ratio / src_ratio, 1);
    float2 uv = (i.uv - 0.5) * k + 0.5;
    return float4(adjust(picture.Sample(linear_clamp, uv).rgb), 1);
}

float hash(float2 p) {
    p = frac(p * float2(123.34, 456.21));
    p += dot(p, p + 45.32);
    return frac(p.x * p.y);
}
float noise(float2 p) {
    float2 i = floor(p), f = frac(p);
    f = f * f * (3 - 2 * f);
    return lerp(lerp(hash(i), hash(i + float2(1, 0)), f.x), lerp(hash(i + float2(0, 1)), hash(i + float2(1, 1)), f.x), f.y);
}

// Slow swell of the land, three octaves.
float ridge(float x) {
    return noise(float2(x, 0.5)) * 0.62 + noise(float2(x * 2.7, 7.5)) * 0.27 + noise(float2(x * 8.0, 13.5)) * 0.11;
}

// "First Light": the minutes before sunrise, with mist drifting between ridges.
float4 ps_dawn(V i) : SV_Target {
    float ratio = view.x / view.y, t = anim.x;
    float2 p = float2(i.uv.x * ratio, i.uv.y);
    // The light breathes over a few minutes; it never quite becomes day.
    float glow = 0.5 + 0.5 * sin(t * 0.021);
    float2 sun = float2(ratio * 0.66, 0.60 - 0.025 * glow);
    float3 col = lerp(float3(0.07, 0.10, 0.16), float3(0.30, 0.31, 0.41), smoothstep(0.0, 0.42, p.y));
    col = lerp(col, float3(0.78, 0.52, 0.42), smoothstep(0.26, 0.60, p.y));
    float d = length((p - sun) * float2(0.72, 1.0));
    col += float3(1.0, 0.66, 0.36) * (0.34 + 0.12 * glow) * exp(-d * 3.4);
    col += float3(1.0, 0.86, 0.62) * smoothstep(0.036, 0.034, length(p - sun)) * 0.8;
    // Last stars, high up.
    float2 g = p * 70;
    float s = hash(floor(g)), tw = 0.6 + 0.4 * sin(t * 0.7 + s * 40);
    col += step(0.982, s) * smoothstep(0.13, 0.0, length(frac(g) - 0.5)) * tw * smoothstep(0.34, 0.02, p.y) * 0.7;
    // Long thin clouds catching the light from below.
    float cloud = noise(float2(p.x * 1.6 + t * 0.006, p.y * 15)) * noise(float2(p.x * 4.1 - t * 0.004, p.y * 31 + 4));
    col = lerp(col, float3(0.95, 0.62, 0.47), smoothstep(0.30, 0.62, cloud) * smoothstep(0.10, 0.36, p.y) * smoothstep(0.60, 0.48, p.y) * 0.55);
    // Ridges from far to near; each has mist at its foot.
    [unroll] for (int n = 0; n < 5; n++) {
        float k = n / 4.0;
        float top = 0.58 + 0.095 * n - (ridge(p.x * (1.1 + 0.5 * k) + n * 19.7) - 0.45) * (0.10 + 0.07 * k);
        float3 land = lerp(float3(0.55, 0.42, 0.44), float3(0.05, 0.08, 0.11), sqrt(k));
        float mist = noise(float2(p.x * 2.2 + t * (0.010 + 0.006 * n) + n * 5.0, p.y * 6.0));
        float depth = saturate((p.y - top) / 0.15);
        land = lerp(land, float3(0.86, 0.64, 0.53), depth * (0.25 + 0.75 * mist) * 0.52 * (1 - k));
        // Light along the crest on the side of the sun.
        land += float3(1.0, 0.62, 0.36) * exp(-abs(p.y - top) * 130) * exp(-abs(p.x - sun.x) * 1.5) * 0.32 * (1 - k);
        float px = 1.2 / view.y;
        col = lerp(col, land, smoothstep(top - px, top + px, p.y));
    }
    // Fine grain hides banding in the sky.
    col += (hash(i.pos.xy) - 0.5) / 200.0;
    return float4(adjust(col), 1);
}
