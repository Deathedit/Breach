//! `sce_sys/param.json`. Owner: sub-agent B.
//!
//! Shape seen in real PS5 dumps (only the fields Breach reads):
//!
//! ```json
//! {
//!   "titleId": "PPSA01341",
//!   "contentVersion": "01.007.000",
//!   "requiredSystemSoftwareVersion": "0x1202000000000000",
//!   "localizedParameters": {
//!     "defaultLanguage": "en-GB",
//!     "en-GB": { "titleName": "…" },
//!     "en-US": { "titleName": "…" }
//!   }
//! }
//! ```
//!
//! Everything else (ageLevel, attributes, pubtools, …) is ignored. Missing or
//! oddly typed fields become empty strings rather than errors.

use serde_json::Value;

#[derive(Debug, thiserror::Error)]
pub enum ParamError {
    #[error("invalid param.json: {0}")]
    Json(#[from] serde_json::Error),
    #[error("param.json is missing {0}")]
    Missing(&'static str),
}

/// The fields Breach reads from `param.json`. Missing fields are empty strings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Param {
    pub title: String,
    pub title_id: String,
    pub content_version: String,
    /// Raw value, e.g. `0x1202000000000000`. See [`format_firmware`].
    pub required_system_software_version: String,
}

impl Param {
    /// `required_system_software_version` formatted for display, e.g. `12.02`.
    pub fn firmware(&self) -> String {
        format_firmware(&self.required_system_software_version)
    }
}

/// Parse `param.json`. Fails only when the bytes are not a JSON object.
pub fn parse(bytes: &[u8]) -> Result<Param, ParamError> {
    // Some tools write a UTF-8 BOM.
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    let root: Value = serde_json::from_slice(bytes)?;
    let obj = root
        .as_object()
        .ok_or(ParamError::Missing("a top-level object"))?;
    Ok(Param {
        title: title(obj.get("localizedParameters")).unwrap_or_default(),
        title_id: string_of(obj.get("titleId")).unwrap_or_default(),
        content_version: string_of(obj.get("contentVersion")).unwrap_or_default(),
        required_system_software_version: obj
            .get("requiredSystemSoftwareVersion")
            .and_then(|v| match v {
                // Seen as a hex string; accept a plain integer as well.
                Value::Number(n) => n.as_u64().map(|n| format!("{n:#x}")),
                other => string_of(Some(other)),
            })
            .unwrap_or_default(),
    })
}

/// A non-empty, trimmed string; numbers are stringified.
fn string_of(v: Option<&Value>) -> Option<String> {
    let s = match v? {
        Value::String(s) => s.trim().to_string(),
        Value::Number(n) => n.to_string(),
        _ => return None,
    };
    (!s.is_empty()).then_some(s)
}

/// `localizedParameters.<defaultLanguage>.titleName`, then `en-US`, then the
/// first language (alphabetically) that has one.
fn title(localized: Option<&Value>) -> Option<String> {
    let loc = localized?.as_object()?;
    let name_in = |lang: &str| string_of(loc.get(lang)?.get("titleName"));
    if let Some(lang) = loc.get("defaultLanguage").and_then(Value::as_str)
        && let Some(t) = name_in(lang)
    {
        return Some(t);
    }
    name_in("en-US").or_else(|| {
        loc.iter()
            .filter(|(k, _)| k.as_str() != "defaultLanguage")
            .find_map(|(_, v)| string_of(v.get("titleName")))
    })
}

/// Format a system software version for display.
///
/// The value is hex with one BCD byte per part, major first:
/// `0x1202000000000000` → `12.02`, `0x0950000000000000` → `9.50`. A 32-bit
/// value (`0x12020000`) is read the same way. Anything else is returned as-is.
pub fn format_firmware(raw: &str) -> String {
    let raw = raw.trim();
    let Some(hex) = raw.strip_prefix("0x").or_else(|| raw.strip_prefix("0X")) else {
        return raw.to_string();
    };
    if hex.is_empty() || hex.len() > 16 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return raw.to_string();
    }
    let width = if hex.len() > 8 { 16 } else { 8 };
    let padded = format!("{hex:0>width$}");
    let major = padded[0..2].trim_start_matches('0');
    let major = if major.is_empty() { "0" } else { major };
    format!("{major}.{}", &padded[2..4])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn firmware_formats() {
        assert_eq!(format_firmware("0x1202000000000000"), "12.02");
        assert_eq!(format_firmware("0x1200000000000000"), "12.00");
        assert_eq!(format_firmware("0x0950000000000000"), "9.50");
        assert_eq!(format_firmware("0x12020000"), "12.02");
        assert_eq!(format_firmware("0x0"), "0.00");
        assert_eq!(format_firmware("12.02"), "12.02");
        assert_eq!(format_firmware("0xZZ"), "0xZZ");
        assert_eq!(format_firmware(""), "");
    }

    #[test]
    fn parses_fields_and_title_fallbacks() {
        let p = parse(
            br#"{"titleId":"PPSA00001","contentVersion":"01.000.000",
            "requiredSystemSoftwareVersion":"0x1202000000000000",
            "localizedParameters":{"defaultLanguage":"fr-FR",
              "fr-FR":{"titleName":"Jeu"},"en-US":{"titleName":"Game"}}}"#,
        )
        .unwrap();
        assert_eq!(p.title, "Jeu");
        assert_eq!(p.title_id, "PPSA00001");
        assert_eq!(p.content_version, "01.000.000");
        assert_eq!(p.firmware(), "12.02");

        // Default language without a title → en-US.
        let p = parse(
            br#"{"localizedParameters":{"defaultLanguage":"ja-JP",
              "ja-JP":{},"en-US":{"titleName":"Game"}}}"#,
        )
        .unwrap();
        assert_eq!(p.title, "Game");

        // No en-US → first language with a title.
        let p = parse(br#"{"localizedParameters":{"de-DE":{"titleName":" Spiel "}}}"#).unwrap();
        assert_eq!(p.title, "Spiel");
    }

    #[test]
    fn tolerates_odd_types_and_missing_fields() {
        let p = parse(
            br#"{"titleId":5,"contentVersion":null,"requiredSystemSoftwareVersion":302120960,
            "localizedParameters":"nope"}"#,
        )
        .unwrap();
        assert_eq!(p.title, "");
        assert_eq!(p.title_id, "5");
        assert_eq!(p.content_version, "");
        assert_eq!(p.required_system_software_version, "0x12020000");
        assert_eq!(p.firmware(), "12.02");
        assert!(parse(b"[]").is_err());
        assert!(parse(b"{").is_err());
        assert!(parse(b"\xEF\xBB\xBF{}").is_ok());
    }
}
