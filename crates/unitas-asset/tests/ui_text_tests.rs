//! The legacy UI `Text` fields the scene parser carries into the schema:
//! the best-fit bounds the author gave and the rich-text flag.
use std::error::Error;
use std::path::Path;
use unitas_asset::scene::{assemble_scene_file_bundle, UiElementComponent, UiTextComponent};

const BEST_FIT_SCENE: &str = "tests/fixtures/ui_text_best_fit.unity";
const PLAIN_SCENE: &str = "tests/fixtures/ui_text_plain.unity";

/// The one text element of a scene fixture.
fn scene_text(scene: &str) -> Result<UiTextComponent, Box<dyn Error>> {
    let assembled = assemble_scene_file_bundle(Path::new(scene))?;
    assembled
        .ui
        .elements
        .into_iter()
        .find_map(|element| match element {
            UiElementComponent::Text(text) => Some(text),
            _ => None,
        })
        .ok_or_else(|| -> Box<dyn Error> {
            format!("the scene {scene} holds no text element").into()
        })
}

#[test]
fn ui_text_scene_carries_the_best_fit_bounds_the_author_gave() -> Result<(), Box<dyn Error>> {
    let text = scene_text(BEST_FIT_SCENE)?;
    let best_fit = text.best_fit.ok_or("the text carries no best fit")?;
    assert!(best_fit.enabled, "the scene asked for the best fit");
    assert_eq!(best_fit.min_size, 10.0, "the scene set the minimum size");
    assert_eq!(best_fit.max_size, 40.0, "the scene set the maximum size");
    assert!(!text.rich_text, "the scene turned the rich-text tags off");
    Ok(())
}

#[test]
fn ui_text_scene_without_the_keys_carries_the_defaults() -> Result<(), Box<dyn Error>> {
    let text = scene_text(PLAIN_SCENE)?;
    assert!(
        text.best_fit.is_none(),
        "a text without the best-fit key does not best fit"
    );
    assert!(
        text.rich_text,
        "Unity's default turns the rich-text tags on"
    );
    Ok(())
}
