//! Opt-in balance and quota requests using the account owner's API key.

use super::{browser_data_file, Currency, Limit, Reading, Usage};
use crate::{http, timefmt};
use serde_json::Value;
use std::io;
use std::path::PathBuf;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::LocalFree;
use windows_sys::Win32::Security::Cryptography::{
    CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
};

struct Account {
    host: &'static str,
    path: &'static str,
    key: &'static str,
    auth: Auth,
    parse: fn(&Value) -> Vec<Limit>,
}

enum Auth { Bearer, Raw, XiApiKey }

fn account(id: &str) -> Option<Account> {
    let (host, path, key, auth, parse): (_, _, _, _, fn(&Value) -> Vec<Limit>) = match id {
        "deepseek-api" => ("api.deepseek.com", "/user/balance", "DEEPSEEK_API_KEY", Auth::Bearer, deepseek),
        "kimi-code" => ("api.kimi.ai", "/coding/v1/usages", "KIMI_CODE_API_KEY", Auth::Bearer, kimi),
        "poe" => ("api.poe.com", "/usage/current_balance", "POE_API_KEY", Auth::Bearer, poe),
        "openrouter" => ("openrouter.ai", "/api/v1/credits", "OPENROUTER_MANAGEMENT_KEY", Auth::Bearer, openrouter),
        "zai" => ("api.z.ai", "/api/monitor/usage/quota/limit", "ZAI_API_KEY", Auth::Raw, zai),
        "minimax" => ("api.minimax.io", "/v1/token_plan/remains", "MINIMAX_API_KEY", Auth::Bearer, minimax),
        "elevenlabs" => ("api.elevenlabs.io", "/v1/user/subscription", "ELEVENLABS_API_KEY", Auth::XiApiKey, elevenlabs),
        _ => return None,
    };
    Some(Account { host, path, key, auth, parse })
}

pub fn supports(id: &str) -> bool {
    account(id).is_some()
}

pub fn key_name(id: &str) -> Option<&'static str> {
    account(id).map(|account| account.key)
}

pub fn key_page(id: &str) -> Option<&'static str> {
    match id {
        "poe" => Some("https://poe.com/api/keys"),
        "deepseek-api" => Some("https://platform.deepseek.com/api_keys"),
        "openrouter" => Some("https://openrouter.ai/settings/management-keys"),
        "elevenlabs" => Some("https://elevenlabs.io/docs/help-center/technical/how-do-i-authorize-myself-using-an-api-key"),
        "kimi-code" => Some("https://www.kimi.com/code/docs/en/kimi-code/faq.html"),
        _ => None,
    }
}

fn valid_key(key: &str) -> bool {
    !key.is_empty() && key.len() <= 2048 && key.bytes().all(|byte| byte.is_ascii_graphic())
}

fn key_file(id: &str) -> PathBuf {
    browser_data_file("account-keys").join(format!("{id}.bin"))
}

fn protect(data: &[u8], encrypt: bool) -> io::Result<Vec<u8>> {
    let input = CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr().cast_mut() };
    let mut output = CRYPT_INTEGER_BLOB { cbData: 0, pbData: null_mut() };
    unsafe {
        let result = if encrypt {
            CryptProtectData(&input, null(), null(), null(), null(), CRYPTPROTECT_UI_FORBIDDEN, &mut output)
        } else {
            CryptUnprotectData(&input, null_mut(), null(), null(), null(), CRYPTPROTECT_UI_FORBIDDEN, &mut output)
        };
        if result == 0 { return Err(io::Error::last_os_error()); }
        if output.pbData.is_null() { return Err(io::Error::other("Empty protected data")); }
        let buffer = std::slice::from_raw_parts_mut(output.pbData, output.cbData as usize);
        let value = buffer.to_vec();
        if !encrypt { buffer.fill(0); }
        LocalFree(output.pbData.cast());
        Ok(value)
    }
}

#[derive(Debug)]
pub enum KeyError { Invalid, Storage }

pub fn save_key(id: &str, key: &str) -> Result<(), KeyError> {
    let key = key.trim();
    if !supports(id) || !valid_key(key) { return Err(KeyError::Invalid); }
    let saved = protect(key.as_bytes(), true).map_err(|_| KeyError::Storage)?;
    let path = key_file(id);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|_| KeyError::Storage)?;
    }
    let temporary = path.with_extension(format!("{}.tmp", std::process::id()));
    if std::fs::write(&temporary, saved).and_then(|()| std::fs::rename(&temporary, &path)).is_err() {
        let _ = std::fs::remove_file(&temporary);
        return Err(KeyError::Storage);
    }
    Ok(())
}

fn read_key(id: &str, environment: &str) -> Option<String> {
    let saved = std::fs::read(key_file(id)).ok()
        .filter(|bytes| bytes.len() <= 16 * 1024)
        .and_then(|bytes| protect(&bytes, false).ok())
        .and_then(|bytes| String::from_utf8(bytes).ok())
        .filter(|key| valid_key(key));
    saved.or_else(|| std::env::var(environment).ok().filter(|key| valid_key(key.trim())))
}

pub fn has_key(id: &str) -> bool {
    key_name(id).is_some_and(|name| read_key(id, name).is_some())
}

pub fn serves(host: &str, path: &str) -> bool {
    if matches!((host, path), ("api.kimi.com", "/coding/v1/usages") | ("api.minimaxi.com", "/v1/token_plan/remains")) {
        return true;
    }
    super::catalog::SERVICES.iter().filter_map(|entry| account(entry.id))
        .any(|account| (host, path) == (account.host, account.path))
}

pub fn fetch(id: &str) -> Result<Usage, String> {
    let account = account(id).ok_or("API source unavailable")?;
    let key = read_key(id, account.key).ok_or("Add an API key in Usage setup")?;
    let key = key.trim();
    let host = match id {
        "kimi-code" if std::env::var("KIMI_CODE_REGION").as_deref() == Ok("cn") => "api.kimi.com",
        "minimax" if std::env::var("MINIMAX_REGION").as_deref() == Ok("cn") => "api.minimaxi.com",
        _ => account.host,
    };
    let (header, authorization) = match account.auth {
        Auth::Bearer => ("Authorization", format!("Bearer {key}")),
        Auth::Raw => ("Authorization", key.to_owned()),
        Auth::XiApiKey => ("xi-api-key", key.to_owned()),
    };
    let body = http::get(host, account.path, &[(header, &authorization), ("Accept", "application/json")])
        .map_err(|error| match error {
            http::Error::Status(401 | 403) => "Check the API key and plan access in Usage setup".into(),
            http::Error::RateLimited(_) => "Rate limited, retrying later".into(),
            http::Error::Status(code) => format!("Provider returned HTTP {code}"),
            http::Error::Network => "Could not reach provider".into(),
        })?;
    let data: Value = serde_json::from_str(&body).map_err(|_| "Invalid quota response")?;
    let limits = (account.parse)(&data);
    if limits.is_empty() {
        return Err("No meter reported for this account".into());
    }
    Ok(Usage::new(None, limits))
}

fn number(value: &Value) -> Option<f64> {
    value.as_f64().or_else(|| value.as_str()?.parse().ok()).filter(|n| n.is_finite())
}

fn balance(label: &str, currency: Currency, units: f64) -> Option<Limit> {
    let cents = (units * 100.0).round();
    if !(-1.0e15..=1.0e15).contains(&cents) {
        return None;
    }
    Some(Limit { label: label.into(), reading: Reading::Balance(currency, cents as i64), resets_at: None })
}

fn deepseek(data: &Value) -> Vec<Limit> {
    data["balance_infos"].as_array().into_iter().flatten().filter_map(|row| {
        let currency = match row["currency"].as_str()? {
            "USD" => Currency::Usd,
            "CNY" => Currency::Cny,
            _ => return None,
        };
        balance("API balance", currency, number(&row["total_balance"])?)
    }).collect()
}

fn poe(data: &Value) -> Vec<Limit> {
    data["current_point_balance"].as_u64().map(|points| Limit {
        label: "Available points".into(),
        reading: Reading::CountLeft(points),
        resets_at: None,
    }).into_iter().collect()
}

fn openrouter(data: &Value) -> Vec<Limit> {
    let data = &data["data"];
    number(&data["total_credits"]).zip(number(&data["total_usage"]))
        .and_then(|(purchased, used)| balance("Credit balance", Currency::Usd, purchased - used))
        .into_iter().collect()
}

fn reset(value: &Value) -> Option<i64> {
    value.as_str().and_then(timefmt::parse_iso)
}

fn kimi_count(label: &str, data: &Value) -> Option<Limit> {
    let cap = number(&data["limit"]).filter(|&n| n > 0.0)?;
    let used = number(&data["used"]).or_else(|| number(&data["remaining"]).map(|left| cap - left))?;
    if used < 0.0 { return None; }
    Some(Limit::percent(label, (used / cap * 100.0).min(100.0), reset(&data["resetTime"])))
}

fn kimi(data: &Value) -> Vec<Limit> {
    let legacy_five_hour = data["limits"].as_array().into_iter().flatten().find_map(|item| {
        let window = &item["window"];
        if number(&window["duration"]) == Some(300.0) && window["timeUnit"] == "TIME_UNIT_MINUTE" {
            kimi_count("5-hour", &item["detail"])
        } else {
            None
        }
    });
    [
        ("limit_5h", "5-hour", legacy_five_hour),
        ("limit_7d", "Weekly", kimi_count("Weekly", &data["usage"])),
        ("limit_month_total", "Membership credits", None),
    ].into_iter().filter_map(|(key, label, legacy)| {
        let pool = &data["usages"][key];
        let current = number(&pool["used_ratio"]).filter(|&n| n >= 0.0)
            .map(|used| Limit::percent(label, (used * 100.0).min(100.0), reset(&pool["reset_time"])));
        match (current, legacy) {
            (Some(mut current), Some(legacy)) => {
                if current.resets_at.zip(legacy.resets_at).is_some_and(|(a, b)| a.abs_diff(b) <= 2) {
                    if let (Reading::PercentUsed(current_used), Reading::PercentUsed(legacy_used)) =
                        (&mut current.reading, legacy.reading) {
                        *current_used = current_used.max(legacy_used);
                    }
                }
                Some(current)
            }
            (current, legacy) => current.or(legacy),
        }
    }).collect()
}

fn zai(data: &Value) -> Vec<Limit> {
    data["data"]["limits"].as_array().into_iter().flatten().filter_map(|row| {
        let kind = row["type"].as_str()?;
        let unit = row["unit"].as_i64()?;
        let count = row["number"].as_i64();
        let label = match (kind, unit, count) {
            ("TOKENS_LIMIT" | "CREDIT_LIMIT", 3, Some(5)) => "5-hour",
            ("TOKENS_LIMIT" | "CREDIT_LIMIT", 6, _) => "Weekly",
            ("TIME_LIMIT", 5, Some(1)) => "MCP calls",
            _ => return None,
        };
        let used = number(&row["percentage"]).filter(|&n| n >= 0.0)?;
        let timestamp = row["nextResetTime"].as_i64().filter(|&n| n > 0)
            .map(|n| if n >= 10_000_000_000 { n / 1000 } else { n });
        Some(Limit::percent(label, used.min(100.0), timestamp))
    }).take(8).collect()
}

fn minimax(data: &Value) -> Vec<Limit> {
    let Some(rows) = data["model_remains"].as_array() else { return vec![] };
    let Some(row) = rows.iter().find(|row| row["model_name"] == "general")
        .or_else(|| (rows.len() == 1).then(|| &rows[0])) else { return vec![] };
    [
        ("5-hour", "current_interval_remaining_percent", "current_interval_status", "end_time"),
        ("Weekly", "current_weekly_remaining_percent", "current_weekly_status", "weekly_end_time"),
    ].into_iter().filter_map(|(label, field, status, end)| {
        if row[status].as_u64() == Some(3) { return None; }
        let left = number(&row[field]).filter(|n| (0.0..=100.0).contains(n))?;
        let resets_at = row[end].as_i64().filter(|&n| n > 0).map(|n| n / 1000);
        Some(Limit::percent(label, 100.0 - left, resets_at))
    }).collect()
}

fn elevenlabs(data: &Value) -> Vec<Limit> {
    let cap = data["character_limit"].as_u64().filter(|&n| n > 0);
    cap.zip(data["character_count"].as_u64()).map(|(limit, used)| {
        let used = used.min(limit) as f64 / limit as f64 * 100.0;
        Limit::percent("Subscription credits", used, data["next_character_count_reset_unix"].as_i64().filter(|&t| t > 0))
    }).into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn account_balances_keep_their_currency_and_units() {
        let limits = deepseek(&json!({"balance_infos": [
            {"currency":"USD","total_balance":"1.23"},
            {"currency":"CNY","total_balance":"0.00"},
            {"currency":"EUR","total_balance":"10.00"}
        ]}));
        assert_eq!(limits.len(), 2);
        assert!(matches!(limits[0].reading, Reading::Balance(Currency::Usd, 123)));
        assert!(matches!(limits[1].reading, Reading::Balance(Currency::Cny, 0)));
        let limits = openrouter(&json!({"data":{"total_credits":100.5,"total_usage":25.75}}));
        assert!(matches!(limits[0].reading, Reading::Balance(Currency::Usd, 7475)));
        let limits = poe(&json!({"current_point_balance":0}));
        assert!(matches!(limits[0].reading, Reading::CountLeft(0)));
        assert!(poe(&json!({})).is_empty());
    }

    #[test]
    fn kimi_matches_only_real_windows_and_keeps_newer_pool_schema() {
        let limits = kimi(&json!({
            "usage":{"limit":"100","used":"12","resetTime":"2026-12-13T02:22:27Z"},
            "limits":[{"window":{"duration":300,"timeUnit":"TIME_UNIT_MINUTE"},
                "detail":{"limit":"20","remaining":"10"}}],
            "usages":{
                "limit_7d":{"used_ratio":0.05,"reset_time":"2026-12-13T02:22:28Z"},
                "limit_month_total":{"used_ratio":0.42}
            }
        }));
        assert_eq!(limits.iter().map(|limit| limit.label.as_str()).collect::<Vec<_>>(), ["5-hour", "Weekly", "Membership credits"]);
        assert!(matches!(limits[0].reading, Reading::PercentUsed(50.0)));
        assert!(matches!(limits[1].reading, Reading::PercentUsed(12.0)));
        assert!(matches!(limits[2].reading, Reading::PercentUsed(42.0)));
        assert!(kimi(&json!({"usages":{"limit_5h":{}}})).is_empty());
    }

    #[test]
    fn zai_separates_coding_windows_and_monitors_mcp_calls() {
        let limits = zai(&json!({"data":{"limits":[
            {"type":"TOKENS_LIMIT","unit":3,"number":5,"percentage":25,"nextResetTime":1797135747000_i64},
            {"type":"CREDIT_LIMIT","unit":6,"number":1,"percentage":10},
            {"type":"TIME_LIMIT","unit":5,"number":1,"percentage":0},
            {"type":"TOKENS_LIMIT","unit":3,"number":2,"percentage":99}
        ]}}));
        assert_eq!(limits.iter().map(|limit| limit.label.as_str()).collect::<Vec<_>>(), ["5-hour", "Weekly", "MCP calls"]);
        assert_eq!(limits[0].resets_at, Some(1797135747));
    }

    #[test]
    fn minimax_and_elevenlabs_use_subscription_meters() {
        let limits = minimax(&json!({"model_remains":[
            {"model_name":"general","current_interval_remaining_percent":100,"current_interval_status":1,
             "current_weekly_remaining_percent":70,"current_weekly_status":1,"weekly_end_time":1797135747000_i64},
            {"model_name":"other","current_weekly_remaining_percent":10}
        ]}));
        assert_eq!(limits.len(), 2);
        assert!(matches!(limits[1].reading, Reading::PercentUsed(30.0)));
        assert_eq!(limits[1].resets_at, Some(1797135747));
        let limits = elevenlabs(&json!({"character_count":125,"character_limit":500,"next_character_count_reset_unix":1797135747}));
        assert!(matches!(limits[0].reading, Reading::PercentUsed(25.0)));
    }
}
