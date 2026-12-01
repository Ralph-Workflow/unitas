use crate::clip::AnimationClip;
use crate::controller::BlendTree2DMode;

pub(crate) fn blend_tree_2d_weights(
    mode: BlendTree2DMode,
    px: f32,
    py: f32,
    children: &[([f32; 2], AnimationClip)],
) -> Vec<f32> {
    let positions: Vec<[f32; 2]> = children.iter().map(|(pos, _)| *pos).collect();
    match mode {
        BlendTree2DMode::SimpleDirectional => simple_directional_2d_weights(px, py, &positions),
        BlendTree2DMode::FreeformDirectional => freeform_directional_2d_weights(px, py, &positions),
        BlendTree2DMode::FreeformCartesian => freeform_cartesian_2d_weights(px, py, &positions),
    }
}

fn vec2_len(v: [f32; 2]) -> f32 {
    (v[0] * v[0] + v[1] * v[1]).sqrt()
}

fn vec2_dot(a: [f32; 2], b: [f32; 2]) -> f32 {
    a[0] * b[0] + a[1] * b[1]
}

fn vec2_cross(a: [f32; 2], b: [f32; 2]) -> f32 {
    a[0] * b[1] - a[1] * b[0]
}

fn vec2_near_zero(v: [f32; 2]) -> bool {
    v[0].abs() <= 1e-5 && v[1].abs() <= 1e-5
}

fn vec2_normalize(v: [f32; 2]) -> Option<[f32; 2]> {
    let len = vec2_len(v);
    if len <= 1e-8 {
        None
    } else {
        Some([v[0] / len, v[1] / len])
    }
}

fn signed_angle(a: [f32; 2], b: [f32; 2]) -> f32 {
    let angle = vec2_dot(a, b).clamp(-1.0, 1.0).acos();
    if vec2_cross(a, b) < 0.0 {
        -angle
    } else {
        angle
    }
}

fn normalize_weights(weights: &mut [f32]) {
    let sum: f32 = weights.iter().sum();
    if sum > 1e-8 {
        for w in weights.iter_mut() {
            *w /= sum;
        }
    }
}

fn average_weights(n: usize) -> Vec<f32> {
    if n == 0 {
        return Vec::new();
    }
    vec![1.0 / n as f32; n]
}

fn simple_directional_2d_weights(px: f32, py: f32, positions: &[[f32; 2]]) -> Vec<f32> {
    let n = positions.len();
    if n == 0 {
        return Vec::new();
    }
    if n == 1 {
        return vec![1.0];
    }
    let input = [px, py];
    if let Some(i_hit) = positions
        .iter()
        .position(|p| (p[0] - px).abs() <= 1e-5 && (p[1] - py).abs() <= 1e-5)
    {
        let mut weights = vec![0.0; n];
        weights[i_hit] = 1.0;
        return weights;
    }
    if vec2_near_zero(input) {
        return average_weights(n);
    }
    let mut weights = vec![0.0; n];
    let mut i_sector_start = None;
    let mut i_sector_end = None;
    let mut i_center = None;
    let mut lhs_cos = f32::NEG_INFINITY;
    let mut rhs_cos = f32::NEG_INFINITY;
    for (i, sample) in positions.iter().enumerate() {
        if vec2_near_zero(*sample) {
            i_center = Some(i);
            continue;
        }
        let Some(sample_n) = vec2_normalize(*sample) else {
            continue;
        };
        let cos_angle = vec2_dot(sample_n, input);
        let sign = sample_n[0] * py - sample_n[1] * px;
        if sign > 0.0 {
            if cos_angle >= rhs_cos {
                rhs_cos = cos_angle;
                i_sector_start = Some(i);
            }
        } else if sign < 0.0 {
            if cos_angle >= lhs_cos {
                lhs_cos = cos_angle;
                i_sector_end = Some(i);
            }
        } else if cos_angle > 0.0 {
            if cos_angle >= rhs_cos {
                rhs_cos = cos_angle;
                i_sector_start = Some(i);
            }
            if cos_angle >= lhs_cos {
                lhs_cos = cos_angle;
                i_sector_end = Some(i);
            }
        } else if cos_angle >= lhs_cos {
            lhs_cos = cos_angle;
            i_sector_end = Some(i);
        }
    }
    let mut center_weight = 0.0;
    match (i_sector_start, i_sector_end) {
        (None, _) | (_, None) => {
            let mut t = 0.0;
            if let Some(i_sample) = i_sector_start.or(i_sector_end) {
                let sample = positions[i_sample];
                let len_sq = vec2_dot(sample, sample);
                if len_sq > 1e-12 {
                    t = (vec2_dot(input, sample) / len_sq).clamp(0.0, 1.0);
                    weights[i_sample] = t;
                }
            }
            center_weight = 1.0 - t;
        }
        (Some(i_a), Some(i_b)) if i_a == i_b => {
            let sample = positions[i_a];
            let len_sq = vec2_dot(sample, sample);
            if len_sq <= 1e-12 {
                center_weight = 1.0;
            } else if i_center.is_none() {
                weights[i_a] = 1.0;
            } else {
                let t = (vec2_dot(input, sample) / len_sq).clamp(0.0, 1.0);
                weights[i_a] = t;
                center_weight = 1.0 - t;
            }
        }
        (Some(i_a), Some(i_b)) => {
            let a = positions[i_a];
            let b = positions[i_b];
            let det = vec2_cross(a, b);
            let (w_a, w_b) = if det.abs() <= 1e-8 {
                (0.0, 0.0)
            } else {
                (vec2_cross(input, b) / det, vec2_cross(input, a) / (-det))
            };
            let sum = w_a + w_b;
            if sum > 1.0 {
                weights[i_a] = w_a / sum;
                weights[i_b] = w_b / sum;
            } else if sum < 0.0 {
                center_weight = 1.0;
            } else {
                weights[i_a] = w_a;
                weights[i_b] = w_b;
                center_weight = 1.0 - sum;
            }
        }
    }
    if center_weight > 0.0 {
        if let Some(i_c) = i_center {
            weights[i_c] = center_weight;
        } else {
            let average = center_weight / n as f32;
            for w in &mut weights {
                *w += average;
            }
        }
    }
    weights
}

fn freeform_cartesian_2d_weights(px: f32, py: f32, positions: &[[f32; 2]]) -> Vec<f32> {
    let n = positions.len();
    if n == 0 {
        return Vec::new();
    }
    if n == 1 {
        return vec![1.0];
    }
    let input = [px, py];
    let mut weights = vec![0.0; n];
    for i in 0..n {
        let pi = positions[i];
        let mut influence = f32::INFINITY;
        let mut outside_hull = false;
        for (j, pj) in positions.iter().enumerate() {
            if i == j {
                continue;
            }
            let pip_input = [input[0] - pi[0], input[1] - pi[1]];
            let pip_j = [pj[0] - pi[0], pj[1] - pi[1]];
            let len_sq = vec2_dot(pip_j, pip_j);
            if len_sq <= 1e-12 {
                continue;
            }
            let t = 1.0 - vec2_dot(pip_input, pip_j) / len_sq;
            if t < 0.0 {
                outside_hull = true;
                break;
            }
            influence = influence.min(t);
        }
        if !outside_hull && influence.is_finite() {
            weights[i] = influence;
        }
    }
    normalize_weights(&mut weights);
    weights
}

fn freeform_directional_2d_weights(px: f32, py: f32, positions: &[[f32; 2]]) -> Vec<f32> {
    const ANGLE_MULTIPLIER: f32 = 2.0;
    let n = positions.len();
    if n == 0 {
        return Vec::new();
    }
    if n == 1 {
        return vec![1.0];
    }
    let input = [px, py];
    let magnitude_x = vec2_len(input);
    let directions: Vec<[f32; 2]> = positions
        .iter()
        .map(|p| {
            let mag = vec2_len(*p);
            if mag <= 1e-5 {
                [0.0, 0.0]
            } else {
                [p[0] / mag, p[1] / mag]
            }
        })
        .collect();
    let magnitudes: Vec<f32> = positions.iter().map(|p| vec2_len(*p)).collect();
    let vix_angles: Vec<f32> = if vec2_near_zero(input) {
        vec![0.0; n]
    } else {
        let direction_x = [input[0] / magnitude_x, input[1] / magnitude_x];
        directions
            .iter()
            .map(|direction_i| {
                if vec2_near_zero(*direction_i) {
                    0.0
                } else {
                    signed_angle(*direction_i, direction_x) * ANGLE_MULTIPLIER
                }
            })
            .collect()
    };
    let mut weights = vec![0.0; n];
    for i in 0..n {
        let magnitude_i = magnitudes[i];
        let direction_i = directions[i];
        let mut min_influence = f32::INFINITY;
        for j in 0..n {
            if i == j {
                continue;
            }
            let magnitude_j = magnitudes[j];
            let direction_j = directions[j];
            let averaged_magnitude = (magnitude_i + magnitude_j) * 0.5;
            if averaged_magnitude <= 1e-8 {
                continue;
            }
            let mut vij_mag = (magnitude_j - magnitude_i) / averaged_magnitude;
            let mut vij_angle = signed_angle(direction_i, direction_j) * ANGLE_MULTIPLIER;
            let mut vix_angle = vix_angles[i];
            if vec2_near_zero(direction_i) {
                vij_angle = vix_angles[j];
                vij_mag = (magnitude_j - magnitude_i) / averaged_magnitude;
            } else if vec2_near_zero(direction_j) {
                vij_angle = vix_angles[i];
            } else if vec2_near_zero(input) {
                vix_angle = vij_angle;
            }
            let vij = [vij_mag, vij_angle];
            let vix = [(magnitude_x - magnitude_i) / averaged_magnitude, vix_angle];
            let vij_len_sq = vec2_dot(vij, vij);
            if vij_len_sq <= 1e-12 {
                continue;
            }
            let influence = 1.0 - vec2_dot(vix, vij) / vij_len_sq;
            if influence <= 0.0 {
                min_influence = 0.0;
                break;
            }
            min_influence = min_influence.min(influence);
        }
        if min_influence.is_finite() {
            weights[i] = min_influence;
        }
    }
    let total: f32 = weights.iter().sum();
    if total > 1e-8 {
        normalize_weights(&mut weights);
    } else {
        weights = average_weights(n);
    }
    weights
}

#[cfg(test)]
mod blend_tree_2d_weight_tests {
    use super::simple_directional_2d_weights;

    #[test]
    fn an_on_axis_sample_shares_its_weight_with_the_center() {
        let weights = simple_directional_2d_weights(0.5, 0.0, &[[0.0, 0.0], [1.0, 0.0]]);
        assert!((weights[0] - 0.5).abs() < 1e-5, "{weights:?}");
        assert!((weights[1] - 0.5).abs() < 1e-5, "{weights:?}");
    }

    #[test]
    fn an_on_axis_sample_without_a_center_takes_the_full_weight() {
        let weights = simple_directional_2d_weights(0.5, 0.0, &[[1.0, 0.0], [-1.0, 0.0]]);
        assert!((weights[0] - 1.0).abs() < 1e-5, "{weights:?}");
        assert!(weights[1].abs() < 1e-5, "{weights:?}");
    }

    #[test]
    fn a_mirrored_pair_blends_towards_the_aimed_sample() {
        let weights =
            simple_directional_2d_weights(0.0, 0.5, &[[0.0, 0.0], [0.0, 1.0], [0.0, -1.0]]);
        assert!((weights[0] - 0.5).abs() < 1e-5, "{weights:?}");
        assert!((weights[1] - 0.5).abs() < 1e-5, "{weights:?}");
        assert!(weights[2].abs() < 1e-5, "{weights:?}");
    }

    #[test]
    fn an_off_axis_sample_blends_its_weight_with_the_center() {
        let weights = simple_directional_2d_weights(0.5, 0.25, &[[0.0, 0.0], [1.0, 0.0]]);
        assert!((weights[0] - 0.5).abs() < 1e-5, "{weights:?}");
        assert!((weights[1] - 0.5).abs() < 1e-5, "{weights:?}");
    }

    #[test]
    fn a_mirrored_off_axis_sample_blends_its_weight_with_the_center() {
        let weights = simple_directional_2d_weights(-0.5, 0.25, &[[0.0, 0.0], [-1.0, 0.0]]);
        assert!((weights[0] - 0.5).abs() < 1e-5, "{weights:?}");
        assert!((weights[1] - 0.5).abs() < 1e-5, "{weights:?}");
    }

    #[test]
    fn an_input_behind_the_sample_leaves_the_weight_with_the_center() {
        let weights = simple_directional_2d_weights(-0.5, 0.25, &[[0.0, 0.0], [1.0, 0.0]]);
        assert!((weights[0] - 1.0).abs() < 1e-5, "{weights:?}");
        assert!(weights[1].abs() < 1e-5, "{weights:?}");
    }

    #[test]
    fn an_input_past_the_sample_gives_the_sample_the_full_weight() {
        let weights = simple_directional_2d_weights(2.0, 0.25, &[[0.0, 0.0], [1.0, 0.0]]);
        assert!(weights[0].abs() < 1e-5, "{weights:?}");
        assert!((weights[1] - 1.0).abs() < 1e-5, "{weights:?}");
    }

    #[test]
    fn a_single_direction_without_a_center_spreads_the_remainder() {
        let weights = simple_directional_2d_weights(0.5, 0.25, &[[1.0, 0.0], [2.0, 0.0]]);
        assert!((weights[0] - 0.375).abs() < 1e-5, "{weights:?}");
        assert!((weights[1] - 0.625).abs() < 1e-5, "{weights:?}");
    }
}
