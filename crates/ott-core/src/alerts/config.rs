//! AL1: bundled default rules + user-file merge (E19 §3/§8).
//!
//! The bundled defaults ship via [`include_str!`] of `default_rules.toml`
//! (E19 §8's four rules + the SA5 ALERTS_V2_SPEC §6 ladder). A user
//! `alerts.toml` **merges by `id`**:
//! field-level overlay over a matching default (override just `threshold`,
//! or set `enabled = false` to silence), new `id`s are appended.
//!
//! Degraded, never fatal (E19 §3): unparseable user TOML keeps the bundled
//! defaults (log + retry on next reload); a rule with an unknown field /
//! bad value is skipped with a warning while the engine keeps running with
//! the rest.

use std::path::PathBuf;

use serde::Deserialize;

use super::rule::Rule;

/// The bundled default rules (E19 §8's four + the SA5 ALERTS_V2_SPEC §6
/// ladder — 13 rules in file order, see `testutil::BUNDLED_IDS`).
pub(crate) const DEFAULT_RULES_TOML: &str = include_str!("default_rules.toml");

/// The user rules overlay path (E19 §3): `alerts.toml` in OTT's config
/// directory — the sibling of `config.toml`
/// ([`Config::default_config_path`](crate::Config::default_config_path)).
/// `None` when the platform cannot determine a home directory; a missing
/// file is normal (bundled defaults only).
pub fn user_rules_path() -> Option<PathBuf> {
    crate::Config::default_config_path().map(|p| p.with_file_name("alerts.toml"))
}

/// Upsert one rule table into the user overlay TOML (AL5 — the Settings
/// rule editor's add/edit persistence): replaces any existing `[[rule]]`
/// table with the same `id`, appends a new one otherwise, and keeps
/// `[engine]`, unknown top-level keys and every other rule untouched.
///
/// The rule serializes with its full field set (optional `label`/`message`
/// omitted when `None` — TOML has no null), so the written entry is a
/// complete, self-contained overlay rule that re-merges cleanly over the
/// bundled defaults (E19 §3 field-level overlay).
///
/// Degraded, never fatal — for the *engine*: an unparseable existing
/// document is an `Err` here (rewriting garbage would silently discard the
/// user's file); the caller surfaces the failure and keeps the session
/// config untouched.
pub fn upsert_user_rule(existing: Option<&str>, rule: &Rule) -> Result<String, String> {
    // Document-level parse/serialize (toml 0.9's `Value`-local `parse` /
    // `to_string` are inline value-fragment semantics — the loader's
    // `toml::from_str` / `toml::to_string` are the document contract).
    let mut doc: toml::Value = match existing {
        Some(text) => toml::from_str(text)
            .map_err(|err| format!("user alerts.toml: TOML parse error: {err}"))?,
        None => toml::Value::Table(toml::Table::default()),
    };
    let table = doc
        .as_table_mut()
        .ok_or_else(|| "user alerts.toml: expected a TOML table at the top level".to_string())?;
    let entry = toml::Value::try_from(rule)
        .map_err(|err| format!("rule '{}': serialize error: {err}", rule.id))?;
    match table.get_mut("rule") {
        Some(toml::Value::Array(rules)) => match rules
            .iter()
            .position(|entry| rule_id(entry) == Some(rule.id.as_str()))
        {
            Some(index) => rules[index] = entry,
            None => rules.push(entry),
        },
        Some(_) => return Err("user alerts.toml: 'rule' is not an array of tables".to_string()),
        None => {
            table.insert("rule".to_string(), toml::Value::Array(vec![entry]));
        }
    }
    // Document-level serialize: `[[rule]]` array-of-tables grammar.
    toml::to_string(&doc).map_err(|err| format!("user alerts.toml: serialize error: {err}"))
}

/// `[engine]` tuning knobs (E19 §3).
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct EngineSettings {
    /// Boot transient guard: `Pending` may accumulate but cannot fire
    /// (Glances `warmup_cycles` analogue). Negative/NaN clamps to 0.
    #[serde(default = "default_warmup_seconds")]
    pub warmup_seconds: f64,
    /// Cap of the recent-alert ring for the UI (0 = history disabled).
    #[serde(default = "default_history_size")]
    pub history_size: usize,
}

fn default_warmup_seconds() -> f64 {
    5.0
}

fn default_history_size() -> usize {
    200
}

impl Default for EngineSettings {
    fn default() -> Self {
        Self {
            warmup_seconds: default_warmup_seconds(),
            history_size: default_history_size(),
        }
    }
}

/// Parse + merge result handed to the [`AlertEngine`](super::AlertEngine).
pub(crate) struct LoadedRules {
    /// Merged `[engine]` settings.
    pub settings: EngineSettings,
    /// Validated rules in merge order (defaults first, then new user ids).
    pub rules: Vec<Rule>,
    /// Non-fatal load warnings (skipped rules, bad fields, parse errors).
    pub warnings: Vec<String>,
}

/// One parsed rules file, kept as raw TOML for the field-level merge.
struct RawDoc {
    engine: Option<toml::Value>,
    rules: Vec<toml::Value>,
}

/// Parse + merge bundled defaults with an optional user overlay (E19 §6
/// `AlertEngine::load` internals).
pub(crate) fn load_rules(bundled: &str, user: Option<&str>) -> LoadedRules {
    let mut warnings = Vec::new();
    let bundled_doc = match parse_doc(bundled, "bundled rules", &mut warnings) {
        Some(doc) => doc,
        None => {
            return LoadedRules {
                settings: EngineSettings::default(),
                rules: Vec::new(),
                warnings,
            }
        }
    };
    // Unparseable user TOML ⇒ keep the bundled defaults (E19 §3).
    let user_doc = user.and_then(|text| parse_doc(text, "user rules", &mut warnings));
    let settings = merge_engine_settings(
        bundled_doc.engine.as_ref(),
        user_doc.as_ref().and_then(|doc| doc.engine.as_ref()),
        &mut warnings,
    );
    let user_rules = user_doc.map(|doc| doc.rules).unwrap_or_default();
    let merged = merge_rule_tables(&bundled_doc.rules, &user_rules, &mut warnings);
    let rules = deserialize_rules(merged, &mut warnings);
    LoadedRules {
        settings,
        rules,
        warnings,
    }
}

/// Parse one rules file into raw tables; `None` = hard parse failure
/// (already warned — the caller degrades, never crashes).
fn parse_doc(text: &str, source: &str, warnings: &mut Vec<String>) -> Option<RawDoc> {
    let value: toml::Value = match toml::from_str(text) {
        Ok(value) => value,
        Err(err) => {
            warnings.push(format!("{source}: TOML parse error: {err}"));
            return None;
        }
    };
    let table = match value.as_table() {
        Some(table) => table,
        None => {
            warnings.push(format!("{source}: expected a TOML table at the top level"));
            return None;
        }
    };
    for key in table.keys() {
        if key != "engine" && key != "rule" {
            warnings.push(format!("{source}: unknown top-level key '{key}' ignored"));
        }
    }
    let engine = table.get("engine").cloned();
    let rules = match table.get("rule") {
        None => Vec::new(),
        Some(value) => match value.as_array() {
            Some(rules) => rules.clone(),
            None => {
                warnings.push(format!("{source}: 'rule' is not an array of tables"));
                Vec::new()
            }
        },
    };
    Some(RawDoc { engine, rules })
}

/// Field-level overlay of the user `[engine]` table over the bundled one,
/// then serde (a malformed table degrades to defaults with a warning).
fn merge_engine_settings(
    bundled: Option<&toml::Value>,
    user: Option<&toml::Value>,
    warnings: &mut Vec<String>,
) -> EngineSettings {
    let mut merged = match bundled.and_then(toml::Value::as_table) {
        Some(table) => toml::Value::Table(table.clone()),
        None => toml::Value::Table(toml::Table::default()),
    };
    if let (Some(base), Some(user_table)) = (merged.as_table_mut(), user.and_then(|v| v.as_table()))
    {
        for (key, value) in user_table {
            base.insert(key.clone(), value.clone());
        }
    }
    match merged.try_into::<EngineSettings>() {
        Ok(settings) => settings,
        Err(err) => {
            warnings.push(format!("engine settings: {err} — defaults applied"));
            EngineSettings::default()
        }
    }
}

/// Merge `[[rule]]` tables by `id` (E19 §3): matching user rules overlay
/// their fields onto the bundled default; unknown ids are appended;
/// duplicates within one file are skipped with a warning.
fn merge_rule_tables(
    bundled: &[toml::Value],
    user: &[toml::Value],
    warnings: &mut Vec<String>,
) -> Vec<toml::Value> {
    let mut merged: Vec<toml::Value> = Vec::with_capacity(bundled.len() + user.len());
    let mut base_ids: Vec<&str> = Vec::new();
    for entry in bundled {
        match rule_id(entry) {
            Some(id) if !base_ids.contains(&id) => {
                base_ids.push(id);
                merged.push(entry.clone());
            }
            Some(id) => warnings.push(format!("bundled rules: duplicate rule id '{id}' skipped")),
            None => warnings.push("bundled rules: rule without id skipped".to_string()),
        }
    }
    let mut user_ids: Vec<String> = Vec::new();
    for entry in user {
        let Some(id) = rule_id(entry).map(str::to_string) else {
            warnings.push("user rules: rule without id skipped".to_string());
            continue;
        };
        if user_ids.contains(&id) {
            warnings.push(format!("user rules: duplicate rule id '{id}' skipped"));
            continue;
        }
        user_ids.push(id.clone());
        match merged
            .iter_mut()
            .find(|entry| rule_id(entry) == Some(id.as_str()))
        {
            // Field-level overlay: the user's keys win, the rest survives.
            Some(base) => {
                if let (Some(base_table), Some(user_table)) =
                    (base.as_table_mut(), entry.as_table())
                {
                    for (key, value) in user_table {
                        base_table.insert(key.clone(), value.clone());
                    }
                }
            }
            None => merged.push(entry.clone()),
        }
    }
    merged
}

/// Deserialize + validate each merged rule; invalid rules are skipped with
/// a warning (E19 §3 — the engine keeps running with the rest).
fn deserialize_rules(merged: Vec<toml::Value>, warnings: &mut Vec<String>) -> Vec<Rule> {
    let mut rules = Vec::new();
    for entry in merged {
        let id = rule_id(&entry).unwrap_or("?").to_string();
        match entry.try_into::<Rule>() {
            Err(err) => warnings.push(format!("rule '{id}': {err} — skipped")),
            Ok(rule) => match rule.validate() {
                Ok(()) => rules.push(rule),
                Err(reason) => warnings.push(format!("rule '{id}': {reason} — skipped")),
            },
        }
    }
    rules
}

/// The `id` field of a rule table, when present and a string.
fn rule_id(entry: &toml::Value) -> Option<&str> {
    entry
        .as_table()
        .and_then(|table| table.get("id"))
        .and_then(toml::Value::as_str)
}
