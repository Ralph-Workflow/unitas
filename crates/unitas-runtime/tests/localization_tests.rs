use unitas_runtime::localization::{LocalizationArgs, LocalizationDatabase, format_smart_string};

const BUNDLE: &str = "locale\ten-GB\tEnglish (GB)\ten\nlocale\tfr\tFrench\t\ntable\ten-GB\tUI\nentry\ten-GB\tUI\tgreeting\tHello {0}\nentry\ten-GB\tUI\titems\t{0:plural, one {# item} other {# items}}\ntable\tfr\tUI\nentry\tfr\tUI\tgreeting\tBonjour {0}\n";

#[test]
fn localization_bundle_resolves_through_the_fallback_chain() -> Result<(), String> {
    let mut database =
        LocalizationDatabase::from_bundle_text(BUNDLE).map_err(|error| error.to_string())?;
    if !database.set_selected_locale("en-GB") {
        return Err("the locale was not selected".to_string());
    }
    let args = LocalizationArgs::with_positional(["Ada"]);
    let greeting = database
        .localized_string("UI", "greeting", &args)
        .ok_or_else(|| "the greeting did not resolve".to_string())?;
    if greeting != "Hello Ada" {
        return Err(format!("the greeting resolved to {greeting}"));
    }
    let french = database
        .resolve_for("fr", "UI", "greeting")
        .ok_or_else(|| "the french greeting did not resolve".to_string())?;
    if french.0 != "fr" {
        return Err(format!("the french greeting came from {}", french.0));
    }
    database.set_default_locale("fr");
    let chain = database.fallback_chain("en-GB");
    if chain.first().map(String::as_str) != Some("en-GB") {
        return Err(format!("the chain starts with {chain:?}"));
    }
    if chain.get(1).map(String::as_str) != Some("en") {
        return Err(format!("the chain continues with {chain:?}"));
    }
    if chain.last().map(String::as_str) != Some("fr") {
        return Err(format!("the chain reaches the default with {chain:?}"));
    }
    Ok(())
}

#[test]
fn localization_plural_and_named_arguments_format() -> Result<(), String> {
    let mut database =
        LocalizationDatabase::from_bundle_text(BUNDLE).map_err(|error| error.to_string())?;
    database.set_selected_locale("en-GB");
    let one = database
        .localized_string("UI", "items", &LocalizationArgs::with_positional(["1"]))
        .ok_or_else(|| "the plural did not resolve".to_string())?;
    if one != "1 item" {
        return Err(format!("the singular resolved to {one}"));
    }
    let many = database
        .localized_string("UI", "items", &LocalizationArgs::with_positional(["4"]))
        .ok_or_else(|| "the plural did not resolve".to_string())?;
    if many != "4 items" {
        return Err(format!("the plural resolved to {many}"));
    }
    let args = LocalizationArgs::with_named([("name", "Ada")]);
    let value = format_smart_string("Hello {name} {{ok}}", &args, "en");
    if value != "Hello Ada {ok}" {
        return Err(format!("the template resolved to {value}"));
    }
    Ok(())
}
