use unitas_animation::{Animator, AnimatorController, AnimatorControllerLayer, LayerBlendingMode};

fn base_controller() -> AnimatorController {
    AnimatorController::new("IK", Vec::new(), Vec::new(), 0, Vec::new())
}

fn layer(ik_pass: bool) -> AnimatorControllerLayer {
    AnimatorControllerLayer {
        name: "Layer".to_string(),
        weight: 1.0,
        mask: None,
        blending_mode: LayerBlendingMode::Override,
        ik_pass,
        states: Vec::new(),
        entry_state: 0,
        transitions: Vec::new(),
    }
}

#[test]
fn default_controller_has_no_ik_pass_layers() {
    let animator = Animator::new(base_controller());
    assert!(animator.ik_pass_layers().is_empty());
}

#[test]
fn base_layer_ik_pass_reports_layer_zero() {
    let mut controller = base_controller();
    controller.ik_pass = true;
    let animator = Animator::new(controller);
    assert_eq!(animator.ik_pass_layers(), vec![0]);
}

#[test]
fn additional_layer_ik_pass_reports_layer_one() {
    let mut controller = base_controller();
    controller.layers = vec![layer(true)];
    let animator = Animator::new(controller);
    assert_eq!(animator.ik_pass_layers(), vec![1]);
}

#[test]
fn base_and_additional_layer_ik_pass_report_both() {
    let mut controller = base_controller();
    controller.ik_pass = true;
    controller.layers = vec![layer(true)];
    let animator = Animator::new(controller);
    assert_eq!(animator.ik_pass_layers(), vec![0, 1]);
}

#[test]
fn layer_without_ik_pass_is_not_reported() {
    let mut controller = base_controller();
    controller.layers = vec![layer(false)];
    let animator = Animator::new(controller);
    assert!(animator.ik_pass_layers().is_empty());
}
