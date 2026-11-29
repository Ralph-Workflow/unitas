use crate::clip::SampledBinding;
use crate::curve::{AnimatedValue, AssetReference};

/// Blends an additive layer into the layers below it. Every target the layer
/// animates contributes the delta between its sampled value and its
/// reference value, scaled by the layer weight, added to the value the lower
/// layers produced. Targets the lower layers do not animate start from the
/// identity value the override blend uses for a missing target.
pub fn blend_additive_layer_bindings(
    lower: &[SampledBinding],
    layer: &[SampledBinding],
    reference: &[SampledBinding],
    weight: f32,
) -> Vec<SampledBinding> {
    let w = if weight.is_finite() {
        weight.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let mut result = Vec::with_capacity(lower.len().max(layer.len()));
    for item in lower {
        let Some(top) = layer.iter().find(|x| x.target == item.target) else {
            result.push(item.clone());
            continue;
        };
        let reference_value = reference
            .iter()
            .find(|x| x.target == item.target)
            .map(|x| x.value);
        let value = match additive_value(&item.value, &top.value, reference_value, w) {
            Some(value) => value,
            None => {
                if w >= 0.5 {
                    top.value
                } else {
                    item.value
                }
            }
        };
        result.push(SampledBinding {
            target: item.target.clone(),
            value,
        });
    }
    for item in layer {
        if result.iter().any(|r| r.target == item.target) {
            continue;
        }
        let reference_value = reference
            .iter()
            .find(|x| x.target == item.target)
            .map(|x| x.value);
        let identity = identity_value(&item.value);
        match additive_value(&identity, &item.value, reference_value, w) {
            Some(value) => result.push(SampledBinding {
                target: item.target.clone(),
                value,
            }),
            None => {
                if w >= 0.5 {
                    result.push(SampledBinding {
                        target: item.target.clone(),
                        value: item.value,
                    });
                }
            }
        }
    }
    result
}

// The value a missing target contributes: the neutral value of its kind.
fn identity_value(value: &AnimatedValue) -> AnimatedValue {
    match value {
        AnimatedValue::Float(_) => AnimatedValue::Float(0.0),
        AnimatedValue::Vector3(_) => AnimatedValue::Vector3([0.0; 3]),
        AnimatedValue::Quaternion(_) => AnimatedValue::Quaternion([0.0, 0.0, 0.0, 1.0]),
        AnimatedValue::Color(_) => AnimatedValue::Color([0.0; 4]),
        AnimatedValue::ObjectReference(_) => AnimatedValue::ObjectReference(AssetReference::NULL),
    }
}

// `base + (layer - reference) * weight`, or `None` for values that carry no
// additive delta (object references and mismatched kinds).
fn additive_value(
    base: &AnimatedValue,
    layer: &AnimatedValue,
    reference: Option<AnimatedValue>,
    weight: f32,
) -> Option<AnimatedValue> {
    let reference = reference.unwrap_or_else(|| identity_value(layer));
    match (base, layer, &reference) {
        (AnimatedValue::Float(b), AnimatedValue::Float(l), AnimatedValue::Float(r)) => {
            Some(AnimatedValue::Float(b + (l - r) * weight))
        }
        (AnimatedValue::Vector3(b), AnimatedValue::Vector3(l), AnimatedValue::Vector3(r)) => {
            Some(AnimatedValue::Vector3([
                b[0] + (l[0] - r[0]) * weight,
                b[1] + (l[1] - r[1]) * weight,
                b[2] + (l[2] - r[2]) * weight,
            ]))
        }
        (
            AnimatedValue::Quaternion(b),
            AnimatedValue::Quaternion(l),
            AnimatedValue::Quaternion(r),
        ) => Some(AnimatedValue::Quaternion([
            b[0] + (l[0] - r[0]) * weight,
            b[1] + (l[1] - r[1]) * weight,
            b[2] + (l[2] - r[2]) * weight,
            b[3] + (l[3] - r[3]) * weight,
        ])),
        (AnimatedValue::Color(b), AnimatedValue::Color(l), AnimatedValue::Color(r)) => {
            Some(AnimatedValue::Color([
                b[0] + (l[0] - r[0]) * weight,
                b[1] + (l[1] - r[1]) * weight,
                b[2] + (l[2] - r[2]) * weight,
                b[3] + (l[3] - r[3]) * weight,
            ]))
        }
        _ => None,
    }
}
