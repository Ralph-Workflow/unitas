use crate::controller::{
    average_weights, vec2_cross, vec2_dot, vec2_len, vec2_near_zero, vec2_normalize,
};

pub(crate) fn simple_directional_2d_weights(px: f32, py: f32, positions: &[[f32; 2]]) -> Vec<f32> {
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
            center_weight = 1.0;
        }
        (Some(i_a), Some(i_b)) if i_a == i_b => {
            let sample = positions[i_a];
            let sample_len = vec2_len(sample);
            if sample_len <= 1e-8 {
                center_weight = 1.0;
            } else if i_center.is_none() {
                weights[i_a] = 1.0;
            } else {
                let ratio = (vec2_len(input) / sample_len).clamp(0.0, 1.0);
                weights[i_a] = ratio;
                center_weight = 1.0 - ratio;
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
}
