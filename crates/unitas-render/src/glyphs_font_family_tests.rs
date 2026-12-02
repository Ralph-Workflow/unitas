use super::*;

#[test]
fn named_font_family_resolves_and_shapes_with_that_family() {
    let mut fonts = FontLibrary::new();
    fonts.load_bundled_font();
    assert!(fonts.resolve_family(BUNDLED_FONT_FAMILY));
    assert_eq!(fonts.family(), Some(BUNDLED_FONT_FAMILY));
    assert!(fonts.diagnostic().is_none());
    let style = TextStyle::new(18.0, 18.0, [1.0, 1.0, 1.0, 1.0]);
    let layout = layout_text(&mut fonts, "Hello", None, &style);
    assert!(!layout.glyphs.is_empty());
    let face = fonts.system.db().face(layout.glyphs[0].cache_key.font_id);
    assert!(
        face.is_some_and(|face| face
            .families
            .iter()
            .any(|(name, _)| name == BUNDLED_FONT_FAMILY)),
        "the glyphs were not shaped with the resolved family"
    );
}

#[test]
fn missing_font_family_falls_back_to_the_bundled_font_with_a_diagnostic() {
    let mut fonts = FontLibrary::new();
    fonts.load_bundled_font();
    assert!(!fonts.resolve_family("No Such Project Font"));
    assert_eq!(fonts.family(), Some(BUNDLED_FONT_FAMILY));
    let diagnostic = fonts.diagnostic().unwrap_or_default();
    assert!(
        diagnostic.contains("No Such Project Font"),
        "the diagnostic must name the missing font: {diagnostic}"
    );
    let style = TextStyle::new(18.0, 18.0, [1.0, 1.0, 1.0, 1.0]);
    let layout = layout_text(&mut fonts, "Hello", None, &style);
    assert!(!layout.glyphs.is_empty());
}

#[test]
fn registered_project_font_resolves_under_its_declared_family() {
    assert!(register_project_font("Project Sans", BUNDLED_FONT.to_vec()));
    let mut fonts = FontLibrary::new();
    assert!(fonts.resolve_family("Project Sans"));
    assert_eq!(fonts.family(), Some(BUNDLED_FONT_FAMILY));
    assert!(fonts.has_family(BUNDLED_FONT_FAMILY));
    let style = TextStyle::new(18.0, 18.0, [1.0, 1.0, 1.0, 1.0]);
    let layout = layout_text(&mut fonts, "Hello", None, &style);
    assert!(!layout.glyphs.is_empty());
}

#[test]
fn text_libraries_adopt_a_family_activated_after_construction() {
    let mut fonts = FontLibrary::new();
    fonts.load_bundled_font();
    assert!(register_project_font(
        "Late Project Font",
        BUNDLED_FONT.to_vec()
    ));
    set_active_font_family("Late Project Font");
    fonts.sync_active_family();
    // The alias resolves to the effective face family the library holds.
    assert_eq!(fonts.family(), Some(BUNDLED_FONT_FAMILY));
    assert!(fonts.has_family(BUNDLED_FONT_FAMILY));
    let style = TextStyle::new(18.0, 18.0, [1.0, 1.0, 1.0, 1.0]);
    let layout = layout_text(&mut fonts, "Hello", None, &style);
    assert!(!layout.glyphs.is_empty());

    // Clearing the active family must not reset an already-resolved library.
    set_active_font_family("");
    fonts.sync_active_family();
    assert_eq!(fonts.family(), Some(BUNDLED_FONT_FAMILY));
    set_active_font_family("");
}

#[test]
fn per_item_font_family_restores_the_previous_selection() {
    let mut fonts = FontLibrary::new();
    fonts.load_bundled_font();
    fonts.set_family(Some(BUNDLED_FONT_FAMILY));
    let style = TextStyle::new(18.0, 18.0, [1.0, 1.0, 1.0, 1.0]);
    let layout = with_item_font_family(&mut fonts, Some("No Such Project Font"), |fonts| {
        layout_text(fonts, "Hello", None, &style)
    });
    assert!(!layout.glyphs.is_empty());
    assert_eq!(
        fonts.family(),
        Some(BUNDLED_FONT_FAMILY),
        "the scoped selection must not leak into the library"
    );
    let diagnostic = fonts.diagnostic().unwrap_or_default();
    assert!(
        diagnostic.contains("No Such Project Font"),
        "the diagnostic must name the missing font: {diagnostic}"
    );
}

#[test]
fn items_without_a_font_family_keep_the_library_family() {
    let mut fonts = FontLibrary::new();
    fonts.load_bundled_font();
    fonts.set_family(Some(BUNDLED_FONT_FAMILY));
    let style = TextStyle::new(18.0, 18.0, [1.0, 1.0, 1.0, 1.0]);
    let before = layout_text(&mut fonts, "Hello", None, &style);
    let after = with_item_font_family(&mut fonts, None, |fonts| {
        layout_text(fonts, "Hello", None, &style)
    });
    assert_eq!(
        before, after,
        "an item without a family must shape exactly as before"
    );
    assert_eq!(fonts.family(), Some(BUNDLED_FONT_FAMILY));
}

#[test]
fn fallback_chain_searches_the_declared_fallbacks_before_the_bundled_font() {
    assert!(register_project_font_with_fallbacks(
        "Chain Tail",
        BUNDLED_FONT.to_vec(),
        &[]
    ));
    assert!(register_project_font_with_fallbacks(
        "Chain Head",
        BUNDLED_FONT.to_vec(),
        &["Chain Tail".to_string()],
    ));
    let chain = font_fallback_chain("Chain Head");
    assert_eq!(chain.first().map(String::as_str), Some("Chain Head"));
    assert_eq!(chain.get(1).map(String::as_str), Some("Chain Tail"));
    assert_eq!(chain.last().map(String::as_str), Some(BUNDLED_FONT_FAMILY));
    assert_eq!(
        font_fallbacks("Chain Head"),
        vec!["Chain Tail".to_string()],
        "the declared fallback list must be readable"
    );
}

#[test]
fn a_registered_family_resolves_through_its_declared_fallbacks() {
    assert!(register_project_font_with_fallbacks(
        "Resolve Tail",
        BUNDLED_FONT.to_vec(),
        &[]
    ));
    assert!(register_project_font_with_fallbacks(
        "Resolve Head",
        BUNDLED_FONT.to_vec(),
        &["Resolve Tail".to_string()],
    ));
    let mut fonts = FontLibrary::new();
    fonts.load_bundled_font();
    assert!(fonts.resolve_family("Resolve Head"));
    assert_eq!(fonts.diagnostic(), None);
    assert!(fonts.has_family(BUNDLED_FONT_FAMILY));
}

#[test]
fn missing_glyph_names_the_character_the_font_and_the_chain() {
    let mut fonts = FontLibrary::new();
    fonts.load_bundled_font();
    let missing = fonts.missing_glyph(Some("No Such Project Font"), "hello 日");
    assert!(
        missing.is_some(),
        "the character no font of the chain renders must be reported"
    );
    let missing = missing.unwrap_or_default();
    assert_eq!(missing.character, '日');
    assert_eq!(missing.font, "No Such Project Font");
    assert!(
        missing.chain.contains(&BUNDLED_FONT_FAMILY.to_string()),
        "the chain must name the bundled font it searched: {:?}",
        missing.chain
    );
    let diagnostic = missing.diagnostic(42, fonts.locale());
    assert!(diagnostic.contains('日'), "the diagnostic: {diagnostic}");
    assert!(
        diagnostic.contains("No Such Project Font"),
        "the diagnostic: {diagnostic}"
    );
    assert!(
        diagnostic.contains(BUNDLED_FONT_FAMILY),
        "the diagnostic: {diagnostic}"
    );
    assert!(
        diagnostic.contains("42"),
        "the diagnostic must name the text object: {diagnostic}"
    );
    assert_eq!(
        diagnostic.lines().count(),
        1,
        "the diagnostic must be one line: {diagnostic}"
    );
}

#[test]
fn a_text_every_font_renders_reports_no_missing_glyph() {
    let mut fonts = FontLibrary::new();
    fonts.load_bundled_font();
    assert_eq!(fonts.missing_glyph(None, "Hello, world!"), None);
}
