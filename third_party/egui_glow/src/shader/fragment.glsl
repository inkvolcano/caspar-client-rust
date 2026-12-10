#ifdef GL_ES
    // To avoid weird distortion issues when rendering text etc, we want highp if possible.
    // But apparently some devices don't support it, so we have to check first.
    #if defined(GL_FRAGMENT_PRECISION_HIGH) && GL_FRAGMENT_PRECISION_HIGH == 1
        precision highp float;
    #else
        precision mediump float;
    #endif
#endif

uniform sampler2D u_sampler;

#ifndef LCD
    #define LCD 0
#endif

#if LCD
    // Patch (CasparCG client): sub-pixel text with dual-source blending, see `lcd.rs`.
    uniform int u_lcd;          // 1 while drawing from the font atlas
    uniform float u_gamma;      // Qt: ClearType contrast / 1000
    uniform float u_bg_light;   // background assumed under light text
    uniform float u_bg_dark;    // background assumed under dark text
    in vec4 v_rgba_in_gamma;
    in vec2 v_tc;
    layout(location = 0, index = 0) out vec4 f_color;
    layout(location = 0, index = 1) out vec4 f_blend;
    #define gl_FragColor f_color
    #define texture2D texture

    // Keep in step with `lcd::qt_blend_opacity`.
    float qt_blend_opacity(float s, float d, float c) {
        if (abs(s - d) < 0.5 / 255.0) {
            return c;
        }
        float blended = pow(pow(s, u_gamma) * c + pow(d, u_gamma) * (1.0 - c), 1.0 / u_gamma);
        return clamp((blended - d) / (s - d), 0.0, 1.0);
    }
#elif NEW_SHADER_INTERFACE
    in vec4 v_rgba_in_gamma;
    in vec2 v_tc;
    out vec4 f_color;
    // a dirty hack applied to support webGL2
    #define gl_FragColor f_color
    #define texture2D texture
#else
    varying vec4 v_rgba_in_gamma;
    varying vec2 v_tc;
#endif

// -----------------------------------------------
// Adapted from
// https://www.shadertoy.com/view/llVGzG
// Originally presented in:
// Jimenez 2014, "Next Generation Post-Processing in Call of Duty"
//
// A good overview can be found in
// https://blog.demofox.org/2022/01/01/interleaved-gradient-noise-a-different-kind-of-low-discrepancy-sequence/
// via https://github.com/rerun-io/rerun/
float interleaved_gradient_noise(vec2 n) {
    float f = 0.06711056 * n.x + 0.00583715 * n.y;
    return fract(52.9829189 * fract(f));
}

vec3 dither_interleaved(vec3 rgb, float levels) {
    float noise = interleaved_gradient_noise(gl_FragCoord.xy);
    // scale down the noise slightly to ensure flat colors aren't getting dithered
    noise = (noise - 0.5) * 0.95;
    return rgb + noise / (levels - 1.0);
}

void main() {
    vec4 texture_in_gamma = texture2D(u_sampler, v_tc);

#if LCD
    // Sub-pixel glyph texels: coverage per channel, alpha 0 (see epaint's `text::lcd`).
    if (u_lcd == 1 && texture_in_gamma.a == 0.0 && any(greaterThan(texture_in_gamma.rgb, vec3(0.0)))) {
        float alpha = v_rgba_in_gamma.a;
        if (alpha <= 0.0) {
            discard;
        }
        vec3 text = clamp(v_rgba_in_gamma.rgb / alpha, 0.0, 1.0);
        float luma = dot(text, vec3(0.299, 0.587, 0.114));
        float background = luma > 0.5 ? u_bg_light : u_bg_dark;
        vec3 opacity = alpha * vec3(
            qt_blend_opacity(text.r, background, texture_in_gamma.r),
            qt_blend_opacity(text.g, background, texture_in_gamma.g),
            qt_blend_opacity(text.b, background, texture_in_gamma.b));
        float max_opacity = max(opacity.r, max(opacity.g, opacity.b));
        f_color = vec4(text * opacity, max_opacity);
        f_blend = vec4(opacity, max_opacity);
        return;
    }
#endif

    // We multiply the colors in gamma space, because that's the only way to get text to look right.
    vec4 frag_color_gamma = v_rgba_in_gamma * texture_in_gamma;

    // Dither the float color down to eight bits to reduce banding.
    // This step is optional for egui backends.
#if DITHERING
    frag_color_gamma.rgb = dither_interleaved(frag_color_gamma.rgb, 256.);
#endif
    gl_FragColor = frag_color_gamma;
#if LCD
    f_blend = vec4(frag_color_gamma.a);
#endif
}
