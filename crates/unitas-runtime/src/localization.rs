use std::collections::BTreeMap;

use unitas_asset::localization::{LocalizationAssets, LocalizationError, parse_bundle_text};

#[derive(Debug, Clone, Default)]
pub struct LocalizationArgs {
    pub positional: Vec<String>,
    pub named: BTreeMap<String, String>,
}

impl LocalizationArgs {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_positional(values: impl IntoIterator<Item = impl Into<String>>) -> Self {
        Self {
            positional: values.into_iter().map(Into::into).collect(),
            named: BTreeMap::new(),
        }
    }

    pub fn with_named(
        values: impl IntoIterator<Item = (impl Into<String>, impl Into<String>)>,
    ) -> Self {
        Self {
            positional: Vec::new(),
            named: values
                .into_iter()
                .map(|(name, value)| (name.into(), value.into()))
                .collect(),
        }
    }

    pub fn parse(text: &str) -> Self {
        let fields: Vec<&str> = text.split('\0').collect();
        let Some((first, rest)) = fields.split_first() else {
            return Self::new();
        };
        let Ok(count) = first.trim().parse::<usize>() else {
            return Self::with_positional(fields.iter().map(|value| value.to_string()));
        };
        let mut args = Self::new();
        let mut index = 0;
        for value in rest.iter().take(count) {
            args.positional.push((*value).to_string());
            index += 1;
        }
        let mut pairs = rest[index..].iter();
        while let Some(name) = pairs.next() {
            let Some(value) = pairs.next() else {
                break;
            };
            args.named.insert((*name).to_string(), (*value).to_string());
        }
        args
    }
}

#[derive(Debug, Clone, Default)]
pub struct LocalizationDatabase {
    tables: BTreeMap<String, BTreeMap<String, BTreeMap<String, String>>>,
    fallback: BTreeMap<String, String>,
    selected: Option<String>,
    default_locale: Option<String>,
}

impl LocalizationDatabase {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn from_bundle_text(text: &str) -> Result<Self, LocalizationError> {
        Ok(Self::from_assets(&parse_bundle_text(text)?))
    }

    pub fn from_assets(assets: &LocalizationAssets) -> Self {
        let mut database = Self::new();
        for locale in &assets.locales {
            database.fallback.insert(
                locale.identifier.clone(),
                locale.fallback.clone().unwrap_or_default(),
            );
        }
        for table in &assets.tables {
            database.insert_table(&table.locale, &table.table, table.entries.clone());
        }
        let default = assets
            .locales
            .iter()
            .find(|locale| locale.fallback.is_none())
            .or_else(|| assets.locales.first())
            .map(|locale| locale.identifier.clone())
            .or_else(|| assets.tables.first().map(|table| table.locale.clone()));
        if let Some(default) = default {
            database.default_locale = Some(default);
        }
        database
    }

    pub fn insert_table(
        &mut self,
        locale: &str,
        table: &str,
        entries: impl IntoIterator<Item = (String, String)>,
    ) {
        let tables = self.tables.entry(locale.to_string()).or_default();
        let values = tables.entry(table.to_string()).or_default();
        for (key, value) in entries {
            values.insert(key, value);
        }
    }

    pub fn set_fallback(&mut self, locale: &str, fallback: &str) {
        if fallback.is_empty() {
            self.fallback.remove(locale);
        } else {
            self.fallback
                .insert(locale.to_string(), fallback.to_string());
        }
    }

    pub fn set_default_locale(&mut self, locale: &str) {
        self.default_locale = Some(locale.to_string());
    }

    pub fn default_locale(&self) -> Option<&str> {
        self.default_locale.as_deref()
    }

    pub fn selected_locale(&self) -> Option<&str> {
        self.selected.as_deref()
    }

    pub fn set_selected_locale(&mut self, locale: &str) -> bool {
        if self.tables.contains_key(locale) || self.fallback.contains_key(locale) {
            self.selected = Some(locale.to_string());
            return true;
        }
        false
    }

    pub fn available_locales(&self) -> Vec<&str> {
        let mut locales: Vec<&str> = self.tables.keys().map(String::as_str).collect();
        for locale in self.fallback.keys() {
            if !locales.contains(&locale.as_str()) {
                locales.push(locale.as_str());
            }
        }
        locales.sort_unstable();
        locales
    }

    pub fn fallback_chain(&self, locale: &str) -> Vec<String> {
        let mut chain: Vec<String> = Vec::new();
        let push = |identifier: &str, chain: &mut Vec<String>| {
            let trimmed = identifier.trim();
            if trimmed.is_empty() || chain.iter().any(|entry| entry == trimmed) {
                return;
            }
            chain.push(trimmed.to_string());
            if let Some(parent) = parent_locale(trimmed)
                && !chain.iter().any(|entry| entry == &parent)
            {
                chain.push(parent);
            }
        };
        push(locale, &mut chain);
        if let Some(fallback) = self.fallback.get(locale) {
            push(fallback, &mut chain);
        }
        if let Some(default) = &self.default_locale {
            push(default, &mut chain);
        }
        chain
    }

    pub fn resolve(&self, table: &str, key: &str) -> Option<(String, String)> {
        let locale = self.selected.clone().unwrap_or_default();
        self.resolve_for(&locale, table, key)
    }

    pub fn resolve_for(&self, locale: &str, table: &str, key: &str) -> Option<(String, String)> {
        for candidate in self.fallback_chain(locale) {
            let Some(entries) = self.tables.get(&candidate) else {
                continue;
            };
            let Some(values) = entries.get(table) else {
                continue;
            };
            if let Some(value) = values.get(key) {
                return Some((candidate, value.clone()));
            }
        }
        None
    }

    pub fn localized_string(
        &self,
        table: &str,
        key: &str,
        args: &LocalizationArgs,
    ) -> Option<String> {
        let locale = self.selected.clone().unwrap_or_default();
        let (found, value) = self.resolve_for(&locale, table, key)?;
        Some(format_smart_string(&value, args, &found))
    }

    pub fn format(&self, template: &str, args: &LocalizationArgs) -> String {
        let locale = self.selected.clone().unwrap_or_default();
        format_smart_string(template, args, &locale)
    }
}

pub fn parent_locale(locale: &str) -> Option<String> {
    let trimmed = locale.trim();
    let separator = trimmed
        .char_indices()
        .find(|(_, character)| *character == '-' || *character == '_')
        .map(|(index, _)| index)?;
    let parent = trimmed[..separator].trim();
    if parent.is_empty() {
        None
    } else {
        Some(parent.to_string())
    }
}

pub fn locale_language(locale: &str) -> String {
    parent_locale(locale).unwrap_or_else(|| locale.trim().to_string())
}

pub fn plural_category(locale: &str, value: &str) -> &'static str {
    let trimmed = value.trim();
    let Ok(number) = trimmed.parse::<f64>() else {
        return "other";
    };
    if locale_language(locale) == "en" {
        let has_fraction = trimmed.contains('.') || trimmed.contains('e') || trimmed.contains('E');
        if number == 1.0 && !has_fraction {
            return "one";
        }
        return "other";
    }
    if number == 1.0 { "one" } else { "other" }
}

pub fn format_smart_string(template: &str, args: &LocalizationArgs, locale: &str) -> String {
    let characters: Vec<char> = template.chars().collect();
    let mut output = String::new();
    let mut index = 0;
    while index < characters.len() {
        match characters[index] {
            '{' if characters.get(index + 1) == Some(&'{') => {
                output.push('{');
                index += 2;
            }
            '}' if characters.get(index + 1) == Some(&'}') => {
                output.push('}');
                index += 2;
            }
            '{' => match placeholder_end(&characters, index) {
                Some(end) => {
                    let inner: String = characters[index + 1..end].iter().collect();
                    output.push_str(&render_placeholder(&inner, args, locale));
                    index = end + 1;
                }
                None => {
                    output.push('{');
                    index += 1;
                }
            },
            character => {
                output.push(character);
                index += 1;
            }
        }
    }
    output
}

fn placeholder_end(characters: &[char], start: usize) -> Option<usize> {
    let mut depth = 0usize;
    let mut index = start;
    while index < characters.len() {
        match characters[index] {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(index);
                }
            }
            _ => {}
        }
        index += 1;
    }
    None
}

fn render_placeholder(inner: &str, args: &LocalizationArgs, locale: &str) -> String {
    let (name, spec) = match inner.split_once(':') {
        Some((name, spec)) => (name.trim(), spec.trim()),
        None => (inner.trim(), ""),
    };
    let Some(value) = lookup(name, args) else {
        return format!("{{{inner}}}");
    };
    if spec.is_empty() {
        return value;
    }
    if let Some(body) = spec.strip_prefix("plural") {
        return render_plural(name, body, &value, args, locale);
    }
    format!("{{{inner}}}")
}

fn lookup(name: &str, args: &LocalizationArgs) -> Option<String> {
    if !name.is_empty() && name.chars().all(|character| character.is_ascii_digit()) {
        let Ok(index) = name.parse::<usize>() else {
            return None;
        };
        return args.positional.get(index).cloned();
    }
    args.named.get(name).cloned()
}

fn render_plural(
    name: &str,
    body: &str,
    value: &str,
    args: &LocalizationArgs,
    locale: &str,
) -> String {
    let branches = parse_plural_branches(body.trim_start_matches(',').trim());
    if branches.is_empty() {
        return format!("{{{name}:plural}}");
    }
    let category = plural_category(locale, value);
    let chosen = branches
        .iter()
        .find(|(candidate, _)| candidate == category)
        .or_else(|| branches.iter().find(|(candidate, _)| candidate == "other"))
        .or_else(|| branches.first());
    let Some((_, text)) = chosen else {
        return String::new();
    };
    let replaced = text.replace('#', value);
    format_smart_string(&replaced, args, locale)
}

fn parse_plural_branches(text: &str) -> Vec<(String, String)> {
    let characters: Vec<char> = text.chars().collect();
    let mut branches: Vec<(String, String)> = Vec::new();
    let mut index = 0;
    while index < characters.len() {
        while index < characters.len() && characters[index].is_whitespace() {
            index += 1;
        }
        let start = index;
        while index < characters.len()
            && !characters[index].is_whitespace()
            && characters[index] != '{'
        {
            index += 1;
        }
        let category: String = characters[start..index].iter().collect();
        while index < characters.len() && characters[index].is_whitespace() {
            index += 1;
        }
        if index >= characters.len() || characters[index] != '{' {
            break;
        }
        let body_start = index + 1;
        let mut depth = 1usize;
        index += 1;
        while index < characters.len() && depth > 0 {
            match characters[index] {
                '{' => depth += 1,
                '}' => depth -= 1,
                _ => {}
            }
            index += 1;
        }
        let end = if depth == 0 { index - 1 } else { index };
        let body: String = characters[body_start..end].iter().collect();
        if !category.is_empty() {
            branches.push((category, body));
        }
    }
    branches
}

#[cfg(test)]
mod tests {
    use super::*;

    const BUNDLE: &str = "locale\ten-GB\tEnglish (GB)\ten\nlocale\tfr\tFrench\t\ntable\ten-GB\tUI\nentry\ten-GB\tUI\tgreeting\tHello {0}\nentry\ten-GB\tUI\titems\t{0:plural, one {# item} other {# items}}\ntable\tfr\tUI\nentry\tfr\tUI\tgreeting\tBonjour {0}\n";

    #[test]
    fn localization_fallback_chain_is_deterministic() -> Result<(), String> {
        let database =
            LocalizationDatabase::from_bundle_text(BUNDLE).map_err(|error| error.to_string())?;
        let chain = database.fallback_chain("en-GB");
        if chain.first().map(String::as_str) != Some("en-GB") {
            return Err(format!("the chain starts with {chain:?}"));
        }
        if chain.get(1).map(String::as_str) != Some("en") {
            return Err(format!("the chain continues with {chain:?}"));
        }
        if chain.get(2).map(String::as_str) != Some("fr") {
            return Err(format!("the chain reaches the default with {chain:?}"));
        }
        Ok(())
    }

    #[test]
    fn localization_resolution_falls_back() -> Result<(), String> {
        let mut database =
            LocalizationDatabase::from_bundle_text(BUNDLE).map_err(|error| error.to_string())?;
        database.set_selected_locale("en-GB");
        let args = LocalizationArgs::with_positional(["Ada"]);
        let value = database
            .localized_string("UI", "greeting", &args)
            .ok_or_else(|| "the greeting did not resolve".to_string())?;
        if value != "Hello Ada" {
            return Err(format!("the greeting resolved to {value}"));
        }
        let french = database
            .resolve_for("fr", "UI", "greeting")
            .ok_or_else(|| "the french greeting did not resolve".to_string())?;
        if french.0 != "fr" {
            return Err(format!("the french greeting came from {}", french.0));
        }
        Ok(())
    }

    #[test]
    fn localization_plural_selects_the_english_rule() -> Result<(), String> {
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
        Ok(())
    }

    #[test]
    fn localization_named_and_escaped_placeholders() -> Result<(), String> {
        let args = LocalizationArgs::with_named([("name", "Ada")]);
        let value = format_smart_string("Hello {name} {{ok}}", &args, "en");
        if value != "Hello Ada {ok}" {
            return Err(format!("the template resolved to {value}"));
        }
        let value = format_smart_string("Hello {missing}", &args, "en");
        if value != "Hello {missing}" {
            return Err(format!("the missing variable resolved to {value}"));
        }
        Ok(())
    }

    #[test]
    fn localization_args_blob_parses() -> Result<(), String> {
        let args = LocalizationArgs::parse("2\u{0}Ada\u{0}42\u{0}name\u{0}Ada");
        if args.positional.len() != 2 || args.positional[1] != "42" {
            return Err("the positional arguments were not read".to_string());
        }
        if args.named.get("name").map(String::as_str) != Some("Ada") {
            return Err("the named arguments were not read".to_string());
        }
        Ok(())
    }
}
