@group(0) @binding(0) var albedo: texture_2d<f32>;
@group(0) @binding(1) var filtering: sampler;

struct Surface {
    @builtin(position) position: vec4f,
    @location(0) normal: vec3f,
    @location(1) uv: vec2f,
}

fn rotate(v: vec2f, angle: f32) -> vec2f {
    return v * cos(angle) + vec2f(-v.y, v.x) * sin(angle);
}

fn turn(v: vec3f, yaw: f32, pitch: f32) -> vec3f {
    let yz = rotate(v.yz, pitch);
    let xz = rotate(vec2f(v.x, yz.y), -yaw);
    return vec3f(xz.x, yz.x, xz.y);
}

// Both source meshes are unrigged and normalized to y = 0..1.
// Blend around the wrist and neck without pulling the hand into the hair.
@vertex
fn vertex(@location(0) position: vec3f, @location(1) normal: vec3f,
          @location(2) uv: vec2f, @location(3) camera: vec4f,
          @location(4) motion: vec4f, @location(5) idle: vec4f) -> Surface {
    let girl = camera.w > 0.5;
    var p = position;
    var n = normal;
    let hand = camera.w * smoothstep(0.065, 0.096, p.z)
             * smoothstep(0.075, 0.115, -p.x) * smoothstep(0.55, 0.66, p.y);
    let wrist = vec2f(-0.139, 0.655);
    let neck = select(vec3f(-0.036, 0.705, 0.0), vec3f(0.033, 0.694, -0.014), girl);
    let head = (1.0 - hand) * smoothstep(neck.y - 0.033, neck.y + 0.045, p.y);
    let upper = smoothstep(0.19, 0.72, p.y);

    // Compress the textured eyelids along each face's eye line during a blink.
    let eyes = select(vec2f(-0.069, 0.834), vec2f(-0.016, 0.819), girl);
    let right = select(vec2f(0.006, 0.833), vec2f(0.071, 0.833), girl);
    let eye = select(eyes, right, p.x > (eyes.x + right.x) * 0.5);
    let delta = p.xy - eye;
    let radius = select(vec2f(0.034, 0.024), vec2f(0.041, 0.035), girl);
    let lid = (1.0 - smoothstep(0.44, 1.0, length(delta / radius))) * smoothstep(0.044, 0.07, p.z);
    p.y -= delta.y * lid * idle.y * 0.91;

    p = vec3f(wrist + rotate(p.xy - wrist, motion.z * hand), p.z);
    n = vec3f(rotate(n.xy, motion.z * hand), n.z);
    p = neck + turn(p - neck, motion.x * head, motion.y * head);
    n = turn(n, motion.x * head, motion.y * head);
    p.y += 0.005 * motion.w * upper;
    p.z += 0.005 * motion.w * upper * (1.0 - head);
    p.x += idle.x * upper;
    p = turn(p, camera.z, 0.0);
    n = turn(n, camera.z, 0.0);
    let xy = vec2f(p.x, p.y - 0.5) * camera.xy;
    return Surface(vec4f(xy, 0.5 - p.z, 1.0), n, uv);
}

fn shade(s: Surface) -> vec3f {
    let color = textureSample(albedo, filtering, s.uv).rgb;
    let n = normalize(s.normal);
    let light = normalize(vec3f(-0.35, 0.62, 0.82));
    // The supplied base colors already include most shadows and highlights.
    return color * (0.94 + 0.15 * dot(n, light));
}

@fragment fn fs_linear(s: Surface) -> @location(0) vec4f {
    return vec4f(shade(s), 1.0);
}

@fragment fn fs_display(s: Surface) -> @location(0) vec4f {
    return vec4f(pow(shade(s), vec3f(1.0 / 2.2)), 1.0);
}
