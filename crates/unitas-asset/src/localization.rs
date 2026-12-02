use std::fmt;
use std::path::PathBuf;

use crate::dependencies::{ImportDiagnostic, ImportOutcome};
use crate::unity_yaml::{self, Node, YamlError};

const LOCALE_IDENTIFIER_FIELDS: [&str; 4] = [
    "m_LocaleIdentifier",
    "m_LocaleId",
    "m_CultureCode",
    "m_LocaleCode",
];
const LOCALE_FALLBACK_FIELDS: [&str; 2] = ["m_FallbackLocale", "m_ParentLocale"];
const TABLE_NAME_FIELDS: [&str; 4] = [
    "m_TableName",
    "m_TableCollectionName",
    "m_SharedTableData",
    "m_Name",
];
const TABLE_DATA_FIELDS: [&str; 3] = ["m_TableData", "m_Entries", "m_SharedTableData"];
const ENTRY_KEY_FIELDS: [&str; 2] = ["m_Key", "m_KeyId"];
const ENTRY_VALUE_FIELDS: [&str; 5] = [
    "m_Localized",
    "m_LocalizedValue",
    "m_Value",
    "m_Text",
    "m_Entry",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LocalizationError {
    Yaml { error: YamlError },
    Text { message: String },
    Io { path: PathBuf, message: String },
    NoDocument,
    MissingLocaleIdentifier,
    MissingTableName,
}

impl fmt::Display for LocalizationError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LocalizationError::Yaml { error } => write!(formatter, "{error}"),
            LocalizationError::Text { message } => {
                write!(
                    formatter,
                    "the localization asset is not valid UTF-8: {message}"
                )
            }
            LocalizationError::Io { path, message } => {
                write!(formatter, "cannot read {}: {message}", path.display())
            }
            LocalizationError::NoDocument => {
                write!(formatter, "the stream contains no localization document")
            }
            LocalizationError::MissingLocaleIdentifier => {
                write!(formatter, "the locale asset carries no locale identifier")
            }
            LocalizationError::MissingTableName => {
                write!(formatter, "the string table asset carries no table name")
            }
        }
    }
}

impl std::error::Error for LocalizationError {}

impl From<YamlError> for LocalizationError {
    fn from(error: YamlError) -> Self {
        LocalizationError::Yaml { error }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LocalizationAssetKind {
    Locale,
    StringTable,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocaleAsset {
    pub identifier: String,
    pub name: String,
    pub fallback: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StringTableAsset {
    pub locale: String,
    pub table: String,
    pub entries: Vec<(String, String)>,
    pub diagnostics: Vec<ImportDiagnostic>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LocalizationAssets {
    pub locales: Vec<LocaleAsset>,
    pub tables: Vec<StringTableAsset>,
    pub diagnostics: Vec<ImportDiagnostic>,
}

pub fn classify_body(body: &Node) -> Option<LocalizationAssetKind> {
    if locale_identifier(body).is_some() {
        return Some(LocalizationAssetKind::Locale);
    }
    if table_name(body).is_some() && table_entries(body).is_some() {
        return Some(LocalizationAssetKind::StringTable);
    }
    None
}

pub fn import_locale_asset(
    bytes: &[u8],
    asset_label: &str,
) -> Result<LocaleAsset, LocalizationError> {
    let stream = parse_stream(bytes)?;
    let body = document_body(&stream).ok_or(LocalizationError::NoDocument)?;
    let identifier = locale_identifier(body).ok_or(LocalizationError::MissingLocaleIdentifier)?;
    let name = scalar_field(body, "m_Name").unwrap_or_else(|| identifier.clone());
    let fallback = LOCALE_FALLBACK_FIELDS
        .iter()
        .find_map(|field| scalar_field(body, field));
    let _ = asset_label;
    Ok(LocaleAsset {
        identifier,
        name,
        fallback,
    })
}

pub fn import_string_table_asset(
    bytes: &[u8],
    asset_label: &str,
) -> Result<StringTableAsset, LocalizationError> {
    let stream = parse_stream(bytes)?;
    let body = document_body(&stream).ok_or(LocalizationError::NoDocument)?;
    let table = table_name(body).ok_or(LocalizationError::MissingTableName)?;
    let locale = locale_identifier(body).unwrap_or_default();
    let (entries, diagnostics) = collect_entries(body, asset_label, &table);
    Ok(StringTableAsset {
        locale,
        table,
        entries,
        diagnostics,
    })
}

pub fn import_localization_bundle(
    bytes: &[u8],
    asset_label: &str,
) -> Result<LocalizationAssets, LocalizationError> {
    let text = std::str::from_utf8(bytes).map_err(|error| LocalizationError::Text {
        message: error.to_string(),
    })?;
    let mut assets = parse_bundle_text(text)?;
    for diagnostic in &mut assets.diagnostics {
        diagnostic.asset = asset_label.to_string();
    }
    Ok(assets)
}

pub fn parse_bundle_text(text: &str) -> Result<LocalizationAssets, LocalizationError> {
    let mut assets = LocalizationAssets::default();
    for (index, line) in text.lines().enumerate() {
        let trimmed = line.trim_end_matches('\r');
        if trimmed.trim().is_empty() || trimmed.trim_start().starts_with('#') {
            continue;
        }
        let fields = split_fields(trimmed);
        let kind = fields.first().map(String::as_str).unwrap_or_default();
        match kind {
            "locale" => {
                if fields.len() < 2 || fields[1].trim().is_empty() {
                    assets.diagnostics.push(malformed_row(
                        index + 1,
                        "a locale row carries no identifier",
                        "the locale row is skipped and its locale stays unavailable",
                    ));
                    continue;
                }
                assets.locales.push(LocaleAsset {
                    identifier: fields[1].trim().to_string(),
                    name: fields
                        .get(2)
                        .map_or_else(String::new, |value| value.trim().to_string()),
                    fallback: fields
                        .get(3)
                        .map(|value| value.trim().to_string())
                        .filter(|value| !value.is_empty()),
                });
            }
            "table" => {
                if fields.len() < 3 {
                    assets.diagnostics.push(malformed_row(
                        index + 1,
                        "a table row carries no locale or table name",
                        "the table row is skipped and its entries stay unavailable",
                    ));
                    continue;
                }
                assets.tables.push(StringTableAsset {
                    locale: fields[1].trim().to_string(),
                    table: fields[2].trim().to_string(),
                    entries: Vec::new(),
                    diagnostics: Vec::new(),
                });
            }
            "entry" => {
                if fields.len() < 5 {
                    assets.diagnostics.push(malformed_row(
                        index + 1,
                        "an entry row carries no locale, table, key, or value",
                        "the entry row is skipped and the key stays untranslated",
                    ));
                    continue;
                }
                let locale = fields[1].trim().to_string();
                let table = fields[2].trim().to_string();
                let key = fields[3].trim().to_string();
                let value = fields[4].clone();
                match assets
                    .tables
                    .iter_mut()
                    .find(|candidate| candidate.locale == locale && candidate.table == table)
                {
                    Some(target) => target.entries.push((key, value)),
                    None => {
                        assets.diagnostics.push(malformed_row(
                            index + 1,
                            &format!("the entry names the unknown table {locale}/{table}"),
                            "the entry row is skipped and the key stays untranslated",
                        ));
                    }
                }
            }
            _ => {
                assets.diagnostics.push(malformed_row(
                    index + 1,
                    &format!("the row kind {kind} is unknown"),
                    "the row is skipped and its content stays unavailable",
                ));
            }
        }
    }
    Ok(assets)
}

pub fn write_bundle_text(assets: &LocalizationAssets) -> String {
    let mut text = String::new();
    for locale in &assets.locales {
        text.push_str(&format!(
            "locale\t{}\t{}\t{}\n",
            escape_field(&locale.identifier),
            escape_field(&locale.name),
            escape_field(locale.fallback.as_deref().unwrap_or_default())
        ));
    }
    for table in &assets.tables {
        text.push_str(&format!(
            "table\t{}\t{}\n",
            escape_field(&table.locale),
            escape_field(&table.table)
        ));
        for (key, value) in &table.entries {
            text.push_str(&format!(
                "entry\t{}\t{}\t{}\t{}\n",
                escape_field(&table.locale),
                escape_field(&table.table),
                escape_field(key),
                escape_field(value)
            ));
        }
    }
    text
}

pub fn localization_import_outcome(
    asset_label: &str,
    result: Result<&LocalizationAssets, &LocalizationError>,
) -> ImportOutcome {
    match result {
        Ok(assets) => {
            if assets.diagnostics.is_empty() {
                ImportOutcome::ready()
            } else {
                ImportOutcome::limited(
                    ImportDiagnostic::new(
                        asset_label,
                        assets
                            .diagnostics
                            .first()
                            .map_or_else(String::new, |diagnostic| diagnostic.issue.clone()),
                        assets
                            .diagnostics
                            .first()
                            .map_or_else(String::new, |diagnostic| diagnostic.consequence.clone()),
                    )
                    .partially_usable(),
                )
            }
        }
        Err(error) => ImportOutcome::failed(ImportDiagnostic::new(
            asset_label,
            error.to_string(),
            "the localization asset cannot be imported and stays untranslated",
        )),
    }
}

fn parse_stream(bytes: &[u8]) -> Result<unity_yaml::Stream, LocalizationError> {
    let text = std::str::from_utf8(bytes).map_err(|error| LocalizationError::Text {
        message: error.to_string(),
    })?;
    Ok(unity_yaml::parse(text)?)
}

fn document_body(stream: &unity_yaml::Stream) -> Option<&Node> {
    stream
        .documents
        .iter()
        .filter(|document| !document.stripped)
        .find_map(|document| {
            let Node::Mapping(entries) = &document.root else {
                return None;
            };
            entries.first().map(|(_, body)| body)
        })
}

fn scalar_field(body: &Node, field: &str) -> Option<String> {
    let node = body.get(field)?;
    let text = node.as_scalar()?.trim();
    if text.is_empty() {
        None
    } else {
        Some(text.to_string())
    }
}

fn locale_identifier(body: &Node) -> Option<String> {
    for field in LOCALE_IDENTIFIER_FIELDS {
        let Some(node) = body.get(field) else {
            continue;
        };
        if let Some(text) = node.as_scalar() {
            let trimmed = text.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
        if let Some(text) = node.get("m_CultureCode").and_then(Node::as_scalar) {
            let trimmed = text.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
    }
    None
}

fn table_name(body: &Node) -> Option<String> {
    for field in TABLE_NAME_FIELDS {
        let Some(node) = body.get(field) else {
            continue;
        };
        if let Some(text) = node.as_scalar() {
            let trimmed = text.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
        if let Some(text) = node.get("m_TableName").and_then(Node::as_scalar) {
            let trimmed = text.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
    }
    None
}

fn table_entries(body: &Node) -> Option<&Node> {
    for field in TABLE_DATA_FIELDS {
        let node = body.get(field)?;
        if node.as_sequence().is_some() || node.as_mapping().is_some() {
            return Some(node);
        }
    }
    None
}

fn collect_entries(
    body: &Node,
    asset_label: &str,
    table: &str,
) -> (Vec<(String, String)>, Vec<ImportDiagnostic>) {
    let mut entries = Vec::new();
    let mut diagnostics = Vec::new();
    let Some(node) = table_entries(body) else {
        return (entries, diagnostics);
    };
    if let Some(items) = node.as_sequence() {
        for (index, item) in items.iter().enumerate() {
            match read_entry(item) {
                Ok((key, value)) => entries.push((key, value)),
                Err(message) => diagnostics.push(malformed_row(
                    index + 1,
                    &message,
                    "the entry is skipped and the key stays untranslated",
                )),
            }
        }
    } else if let Some(fields) = node.as_mapping() {
        for (key, value) in fields {
            let Some(text) = value.as_scalar() else {
                diagnostics.push(malformed_row(
                    0,
                    &format!("the entry {key} carries no value"),
                    "the entry is skipped and the key stays untranslated",
                ));
                continue;
            };
            entries.push((key.clone(), text.to_string()));
        }
    }
    for diagnostic in &mut diagnostics {
        diagnostic.asset = asset_label.to_string();
        diagnostic.sub_object = Some(table.to_string());
    }
    (entries, diagnostics)
}

fn read_entry(item: &Node) -> Result<(String, String), String> {
    let key = ENTRY_KEY_FIELDS
        .iter()
        .find_map(|field| item.get(field).and_then(Node::as_scalar))
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .ok_or_else(|| "the entry carries no key".to_string())?;
    for field in ENTRY_VALUE_FIELDS {
        let Some(node) = item.get(field) else {
            continue;
        };
        if let Some(text) = node.as_scalar() {
            return Ok((key.to_string(), text.to_string()));
        }
        if let Some(text) = node
            .get("m_Localized")
            .or_else(|| node.get("m_Value"))
            .or_else(|| node.get("m_Text"))
            .and_then(Node::as_scalar)
        {
            return Ok((key.to_string(), text.to_string()));
        }
    }
    Err(format!("the entry {key} carries no value"))
}

fn malformed_row(line: usize, issue: &str, consequence: &str) -> ImportDiagnostic {
    let mut diagnostic = ImportDiagnostic::new("", issue.to_string(), consequence.to_string());
    if line > 0 {
        diagnostic = diagnostic.with_context(format!("row {line}"));
    }
    diagnostic
}

fn split_fields(line: &str) -> Vec<String> {
    let mut fields = Vec::new();
    let mut current = String::new();
    let mut characters = line.chars().peekable();
    while let Some(character) = characters.next() {
        match character {
            '\\' => match characters.peek() {
                Some('t') => {
                    characters.next();
                    current.push('\t');
                }
                Some('n') => {
                    characters.next();
                    current.push('\n');
                }
                Some('r') => {
                    characters.next();
                    current.push('\r');
                }
                Some('\\') => {
                    characters.next();
                    current.push('\\');
                }
                _ => current.push('\\'),
            },
            '\t' => {
                fields.push(std::mem::take(&mut current));
            }
            _ => current.push(character),
        }
    }
    fields.push(current);
    fields
}

fn escape_field(value: &str) -> String {
    let mut escaped = String::new();
    for character in value.chars() {
        match character {
            '\\' => escaped.push_str("\\\\"),
            '\t' => escaped.push_str("\\t"),
            '\n' => escaped.push_str("\\n"),
            '\r' => escaped.push_str("\\r"),
            _ => escaped.push(character),
        }
    }
    escaped
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOCALE_YAML: &str = "%YAML 1.1\n%TAG !u! tag:unity3d.com,2011:\n--- !u!114 &11400000\nMonoBehaviour:\n  m_Name: English (United Kingdom)\n  m_LocaleIdentifier:\n    m_CultureCode: en-GB\n  m_FallbackLocale: en\n";

    const TABLE_YAML: &str = "%YAML 1.1\n%TAG !u! tag:unity3d.com,2011:\n--- !u!114 &11400000\nMonoBehaviour:\n  m_Name: UI\n  m_TableName: UI\n  m_TableData:\n  - m_Key: greeting\n    m_Localized: Hello\n  - m_Key: broken\n";

    #[test]
    fn localization_locale_import_reads_the_culture_code() -> Result<(), String> {
        let locale = import_locale_asset(LOCALE_YAML.as_bytes(), "Locale.asset")
            .map_err(|error| error.to_string())?;
        if locale.identifier != "en-GB" {
            return Err(format!("expected en-GB, got {}", locale.identifier));
        }
        if locale.fallback.as_deref() != Some("en") {
            return Err("the fallback locale was not read".to_string());
        }
        Ok(())
    }

    #[test]
    fn localization_table_import_reads_entries() -> Result<(), String> {
        let table = import_string_table_asset(TABLE_YAML.as_bytes(), "UI.asset")
            .map_err(|error| error.to_string())?;
        if table.table != "UI" {
            return Err(format!("expected UI, got {}", table.table));
        }
        if table.entries.len() != 1 {
            return Err(format!("expected one entry, got {}", table.entries.len()));
        }
        if table.entries[0].0 != "greeting" || table.entries[0].1 != "Hello" {
            return Err("the greeting entry was not read".to_string());
        }
        Ok(())
    }

    #[test]
    fn localization_malformed_rows_are_reported() -> Result<(), String> {
        let table = import_string_table_asset(TABLE_YAML.as_bytes(), "UI.asset")
            .map_err(|error| error.to_string())?;
        if table.diagnostics.is_empty() {
            return Err("the malformed row was not reported".to_string());
        }
        if !table.diagnostics[0].issue.contains("no value") {
            return Err("the malformed row names no cause".to_string());
        }
        Ok(())
    }

    #[test]
    fn localization_bundle_round_trips() -> Result<(), String> {
        let text = "locale\ten\tEnglish\t\ntable\ten\tUI\nentry\ten\tUI\tgreeting\tHello\n";
        let assets = parse_bundle_text(text).map_err(|error| error.to_string())?;
        if assets.locales.len() != 1 || assets.tables.len() != 1 {
            return Err("the bundle rows were not read".to_string());
        }
        if assets.tables[0].entries.len() != 1 {
            return Err("the bundle entry was not read".to_string());
        }
        let written = write_bundle_text(&assets);
        let again = parse_bundle_text(&written).map_err(|error| error.to_string())?;
        if again != assets {
            return Err("the bundle did not round trip".to_string());
        }
        Ok(())
    }

    #[test]
    fn localization_bundle_reports_unknown_rows() -> Result<(), String> {
        let assets = parse_bundle_text("nonsense\tx\n").map_err(|error| error.to_string())?;
        if assets.diagnostics.is_empty() {
            return Err("the unknown row was not reported".to_string());
        }
        Ok(())
    }

    #[test]
    fn localization_body_classification() -> Result<(), String> {
        let stream = parse_stream(LOCALE_YAML.as_bytes()).map_err(|error| error.to_string())?;
        let body = document_body(&stream).ok_or_else(|| "no body".to_string())?;
        if classify_body(body) != Some(LocalizationAssetKind::Locale) {
            return Err("the locale body was not classified".to_string());
        }
        let stream = parse_stream(TABLE_YAML.as_bytes()).map_err(|error| error.to_string())?;
        let body = document_body(&stream).ok_or_else(|| "no body".to_string())?;
        if classify_body(body) != Some(LocalizationAssetKind::StringTable) {
            return Err("the table body was not classified".to_string());
        }
        Ok(())
    }
}
