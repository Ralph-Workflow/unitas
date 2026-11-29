//! Shared f32 vector/rotation math for animation blending and IK.

use super::AnimatedValue;
use unitas_core::{IDENTITY_ROTATION, multiply_rotation, normalize_rotation};

pub(super) fn sanitize_weight(weight: f32) -> f32 {
    if weight.is_finite() {
        weight.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

pub(super) fn blend_vector(a: [f32; 3], b: [f32; 3], weight: f32) -> [f32; 3] {
    match AnimatedValue::Vector3(a).blend(&AnimatedValue::Vector3(b), weight) {
        AnimatedValue::Vector3(value) => value,
        _ => b,
    }
}

pub(super) fn blend_quaternion(a: [f32; 4], b: [f32; 4], weight: f32) -> [f32; 4] {
    match AnimatedValue::Quaternion(a).blend(&AnimatedValue::Quaternion(b), weight) {
        AnimatedValue::Quaternion(value) => value,
        _ => b,
    }
}

pub(super) fn subtract_vectors(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

pub(super) fn add_vectors(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

pub(super) fn scale_vector(v: [f32; 3], factor: f32) -> [f32; 3] {
    [v[0] * factor, v[1] * factor, v[2] * factor]
}

pub(super) fn lerp_vector(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

pub(super) fn dot_product(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub(super) fn cross_product(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

pub(super) fn vector_length(v: [f32; 3]) -> f32 {
    dot_product(v, v).sqrt()
}

pub(super) fn normalize_vector(v: [f32; 3], fallback: [f32; 3]) -> [f32; 3] {
    let len = vector_length(v);
    if len > 1e-6 && len.is_finite() {
        scale_vector(v, 1.0 / len)
    } else {
        fallback
    }
}

pub(super) fn perpendicular_component(v: [f32; 3], unit_axis: [f32; 3]) -> [f32; 3] {
    let proj = dot_product(v, unit_axis);
    subtract_vectors(v, scale_vector(unit_axis, proj))
}

pub(super) fn fallback_perpendicular(candidate: [f32; 3], unit_axis: [f32; 3]) -> [f32; 3] {
    let len = vector_length(candidate);
    if len > 1e-6 && len.is_finite() {
        return scale_vector(candidate, 1.0 / len);
    }
    let reference = if unit_axis[0].abs() < 0.9 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    normalize_vector(cross_product(unit_axis, reference), [0.0, 0.0, 1.0])
}

pub(super) fn rotation_from_to(from: [f32; 3], to: [f32; 3]) -> [f32; 4] {
    rotation_from_to_with_up(from, to, [0.0, 1.0, 0.0])
}

pub(super) fn rotation_from_to_with_up(
    from: [f32; 3],
    to: [f32; 3],
    up_hint: [f32; 3],
) -> [f32; 4] {
    let u = normalize_vector(from, [0.0, 0.0, 1.0]);
    let v = normalize_vector(to, u);
    let d = dot_product(u, v).clamp(-1.0, 1.0);
    if d >= 1.0 - 1e-6 {
        return IDENTITY_ROTATION;
    }
    if d <= -1.0 + 1e-6 {
        let ortho = fallback_perpendicular(perpendicular_component(up_hint, u), u);
        return normalize_rotation([ortho[0], ortho[1], ortho[2], 0.0]);
    }
    let axis = cross_product(u, v);
    normalize_rotation([axis[0], axis[1], axis[2], 1.0 + d])
}

pub(super) fn slerp_rotation(a: [f32; 4], b: [f32; 4], t: f32) -> [f32; 4] {
    let t = sanitize_weight(t);
    if t <= 1e-6 {
        return normalize_rotation(a);
    }
    if t >= 1.0 - 1e-6 {
        return normalize_rotation(b);
    }
    let qa = normalize_rotation(a);
    let mut qb = normalize_rotation(b);
    let mut cos_half = qa[0] * qb[0] + qa[1] * qb[1] + qa[2] * qb[2] + qa[3] * qb[3];
    if cos_half < 0.0 {
        qb = [-qb[0], -qb[1], -qb[2], -qb[3]];
        cos_half = -cos_half;
    }
    if cos_half > 0.9995 {
        return normalize_rotation([
            qa[0] + (qb[0] - qa[0]) * t,
            qa[1] + (qb[1] - qa[1]) * t,
            qa[2] + (qb[2] - qa[2]) * t,
            qa[3] + (qb[3] - qa[3]) * t,
        ]);
    }
    let half_angle = cos_half.clamp(-1.0, 1.0).acos();
    let sin_half = half_angle.sin();
    if sin_half.abs() <= 1e-6 {
        return qa;
    }
    let ratio_a = ((1.0 - t) * half_angle).sin() / sin_half;
    let ratio_b = (t * half_angle).sin() / sin_half;
    normalize_rotation([
        qa[0] * ratio_a + qb[0] * ratio_b,
        qa[1] * ratio_a + qb[1] * ratio_b,
        qa[2] * ratio_a + qb[2] * ratio_b,
        qa[3] * ratio_a + qb[3] * ratio_b,
    ])
}

pub(super) fn conjugate_rotation(rotation: [f32; 4]) -> [f32; 4] {
    [-rotation[0], -rotation[1], -rotation[2], rotation[3]]
}

pub(super) fn rotation_delta(previous: [f32; 4], current: [f32; 4]) -> [f32; 4] {
    multiply_rotation(current, conjugate_rotation(previous))
}
