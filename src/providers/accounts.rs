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

enum Auth { Bearer, Raw, XiApiKey, Anthropic, Runway, Fal, XKey, Ideogram }

fn account(id: &str) -> Option<Account> {
    let (host, path, key, auth, parse): (_, _, _, _, fn(&Value) -> Vec<Limit>) = match id {
        "deepseek-api" => ("api.deepseek.com", "/user/balance", "DEEPSEEK_API_KEY", Auth::Bearer, deepseek),
        "kimi-code" => ("api.kimi.ai", "/coding/v1/usages", "KIMI_CODE_API_KEY", Auth::Bearer, kimi),
        "poe" => ("api.poe.com", "/usage/current_balance", "POE_API_KEY", Auth::Bearer, poe),
        "openrouter" => ("openrouter.ai", "/api/v1/credits", "OPENROUTER_MANAGEMENT_KEY", Auth::Bearer, openrouter),
        "zai" => ("api.z.ai", "/api/monitor/usage/quota/limit", "ZAI_API_KEY", Auth::Raw, zai),
        "minimax" => ("api.minimax.io", "/v1/token_plan/remains", "MINIMAX_API_KEY", Auth::Bearer, minimax),
        "elevenlabs" => ("api.elevenlabs.io", "/v1/user/subscription", "ELEVENLABS_API_KEY", Auth::XiApiKey, elevenlabs),
        "openai-api" => ("api.openai.com", "/v1/organization/costs", "OPENAI_ADMIN_KEY", Auth::Bearer, openai_cost),
        "anthropic-api" => ("api.anthropic.com", "/v1/organizations/analytics/cost", "ANTHROPIC_ADMIN_KEY", Auth::Anthropic, anthropic_cost),
        "runway-api" => ("api.dev.runwayml.com", "/v1/organization", "RUNWAYML_API_SECRET", Auth::Runway, runway),
        "luma-api" => ("api.lumalabs.ai", "/dream-machine/v1/credits", "LUMAAI_API_KEY", Auth::Bearer, luma),
        "stability-api" => ("api.stability.ai", "/v1/user/balance", "STABILITY_API_KEY", Auth::Bearer, stability),
        "fal-api" => ("api.fal.ai", "/v1/account/billing", "FAL_BILLING_KEY", Auth::Fal, fal),
        "vercel-ai-gateway" => ("ai-gateway.vercel.sh", "/v1/credits", "AI_GATEWAY_API_KEY", Auth::Bearer, vercel),
        "tavily-api" => ("api.tavily.com", "/usage", "TAVILY_API_KEY", Auth::Bearer, tavily),
        "firecrawl-api" => ("api.firecrawl.dev", "/v2/team/credit-usage", "FIRECRAWL_API_KEY", Auth::Bearer, firecrawl),
        "xai-api" => ("management-api.x.ai", "/v1/billing/teams/", "XAI_MANAGEMENT_API_KEY", Auth::Bearer, xai),
        "bfl-api" => ("api.bfl.ai", "/v1/credits", "BFL_API_KEY", Auth::XKey, stability),
        "openrouter-key" => ("openrouter.ai", "/api/v1/key", "OPENROUTER_API_KEY", Auth::Bearer, openrouter_key),
        "elicit-api" => ("elicit.com", "/api/v2/usage", "ELICIT_API_KEY", Auth::Bearer, elicit),
        "context7-api" => ("context7.com", "/api/v2/usage", "CONTEXT7_API_KEY", Auth::Bearer, context7),
        "recraft-api" => ("external.api.recraft.ai", "/v1/users/me", "RECRAFT_API_TOKEN", Auth::Bearer, stability),
        "ideogram-api" => ("api.ideogram.ai", "/v2/account/usage", "IDEOGRAM_API_KEY", Auth::Ideogram, ideogram),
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
        "openai-api" => Some("https://platform.openai.com/settings/organization/admin-keys"),
        "anthropic-api" => Some("https://platform.claude.com/settings/admin-keys"),
        "runway-api" => Some("https://dev.runwayml.com/"),
        "luma-api" => Some("https://platform.lumalabs.ai/"),
        "stability-api" => Some("https://platform.stability.ai/account/keys"),
        "fal-api" => Some("https://fal.ai/dashboard/keys"),
        "vercel-ai-gateway" => Some("https://vercel.com/ai-gateway"),
        "tavily-api" => Some("https://app.tavily.com/"),
        "firecrawl-api" => Some("https://www.firecrawl.dev/app/api-keys"),
        "xai-api" => Some("https://console.x.ai/"),
        "bfl-api" => Some("https://dashboard.bfl.ai/"),
        "openrouter-key" => Some("https://openrouter.ai/settings/keys"),
        "elicit-api" => Some("https://elicit.com/"),
        "context7-api" => Some("https://context7.com/dashboard"),
        "recraft-api" => Some("https://www.recraft.ai/api"),
        "ideogram-api" => Some("https://ideogram.ai/manage-api"),
        _ => None,
    }
}

pub fn purpose(id: &str) -> Option<&'static str> {
    match id {
        "openai-api" => Some("Shows this month’s OpenAI API spend for your organization. Use an organization Admin API key."),
        "anthropic-api" => Some("Shows this month’s Claude API spend for your Console organization. Use an Admin API key."),
        "runway-api" => Some("Shows the credit balance in your Runway developer organization. Use a key from the Developer Portal."),
        "luma-api" => Some("Shows your Dream Machine developer credit balance in USD. Use a Dream Machine API key."),
        "stability-api" => Some("Shows the API credit balance for your default Stability AI organization."),
        "fal-api" => Some("Shows your fal account credit balance. Choose a Readonly or Billing key with billing:usage:read access."),
        "vercel-ai-gateway" => Some("Shows the credit balance and lifetime spend for the Vercel team behind your AI Gateway key."),
        "tavily-api" => Some("Shows the current billing cycle’s included Tavily credits. Pay-as-you-go credits are billed separately."),
        "firecrawl-api" => Some("Shows remaining Firecrawl credits for the team associated with your API key."),
        "xai-api" => Some("Shows the prepaid API balance for your xAI team. Find the team ID and create a Management API key in the console."),
        "bfl-api" => Some("Shows your Black Forest Labs credit balance for the FLUX developer API."),
        "openrouter-key" => Some("Use your model API key to see that key’s reported budget and monthly spend."),
        "elicit-api" => Some("Shows the reported research-plan usage and reset time for the account behind your Elicit API key."),
        "context7-api" => Some("Shows your included Context7 requests and the teamspace’s monthly extra costs when applicable."),
        "recraft-api" => Some("Shows your Recraft developer credit balance. Use a token from the Recraft API Portal."),
        "ideogram-api" => Some("Shows this month’s Ideogram API spend. Use a key owned by an administrator in your Ideogram organization."),
        "openrouter" => Some("Shows the credit balance for your OpenRouter account. Use a management key."),
        "elevenlabs" => Some("Shows the credits used on your ElevenLabs subscription. Use a key with User Read access."),
        "deepseek-api" => Some("Shows the prepaid balance in your DeepSeek developer account."),
        "poe" => Some("Shows the points available to your authenticated Poe account."),
        "kimi-code" | "zai" | "minimax" => Some("Shows the usage windows available on your coding plan."),
        _ => None,
    }
}

pub fn related_api(id: &str) -> Option<&'static str> {
    match id {
        "codex" => Some("openai-api"),
        "claude" => Some("anthropic-api"),
        "runway" => Some("runway-api"),
        "deepseek" => Some("deepseek-api"),
        "grok" => Some("xai-api"),
        _ => None,
    }
}

pub fn account_id_label(id: &str) -> Option<&'static str> {
    (id == "xai-api").then_some("Team ID")
}

fn valid_account_id(id: &str) -> bool {
    (1..=80).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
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
pub enum KeyError { Invalid, AccountId, Storage }

pub fn save_key(id: &str, key: &str, account_id: Option<&str>) -> Result<(), KeyError> {
    let key = key.trim();
    if !supports(id) || !valid_key(key) { return Err(KeyError::Invalid); }
    let credential = if account_id_label(id).is_some() {
        let account_id = account_id.map(str::trim).filter(|value| valid_account_id(value)).ok_or(KeyError::AccountId)?;
        format!("{key}\n{account_id}")
    } else {
        key.to_owned()
    };
    let saved = protect(credential.as_bytes(), true).map_err(|_| KeyError::Storage)?;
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

struct Credential {
    key: String,
    account_id: Option<String>,
}

fn decode_credential(id: &str, value: String) -> Option<Credential> {
    if account_id_label(id).is_some() {
        let (key, account_id) = value.split_once('\n')?;
        return (valid_key(key) && valid_account_id(account_id))
            .then(|| Credential { key: key.into(), account_id: Some(account_id.into()) });
    }
    valid_key(&value).then_some(Credential { key: value, account_id: None })
}

fn read_key(id: &str, environment: &str) -> Option<Credential> {
    let saved = std::fs::read(key_file(id)).ok()
        .filter(|bytes| bytes.len() <= 16 * 1024)
        .and_then(|bytes| protect(&bytes, false).ok())
        .and_then(|bytes| String::from_utf8(bytes).ok())
        .and_then(|value| decode_credential(id, value));
    saved.or_else(|| {
        let key = std::env::var(environment).ok()?;
        let key = key.trim();
        if id == "xai-api" {
            decode_credential(id, format!("{key}\n{}", std::env::var("XAI_TEAM_ID").ok()?.trim()))
        } else {
            decode_credential(id, key.into())
        }
    })
}

pub fn has_key(id: &str) -> bool {
    key_name(id).is_some_and(|name| read_key(id, name).is_some())
}

pub fn serves(host: &str, path: &str) -> bool {
    if matches!((host, path), ("api.kimi.com", "/coding/v1/usages") | ("api.minimaxi.com", "/v1/token_plan/remains")) {
        return true;
    }
    if host == "management-api.x.ai" {
        return path.strip_prefix("/v1/billing/teams/").and_then(|route| route.strip_suffix("/prepaid/balance"))
            .is_some_and(valid_account_id);
    }
    let (route, query) = path.split_once('?').unwrap_or((path, ""));
    let Some(account) = super::catalog::SERVICES.iter().filter_map(|entry| account(entry.id))
        .find(|account| (host, route) == (account.host, account.path)) else { return false };
    match account.path {
        "/v1/organization/costs" => query.strip_prefix("start_time=").and_then(|q| q.strip_suffix("&limit=31"))
            .is_some_and(|q| (1..=11).contains(&q.len()) && q.bytes().all(|b| b.is_ascii_digit())),
        "/v1/organizations/analytics/cost" => query.strip_prefix("starting_at=")
            .is_some_and(is_utc_month_start),
        "/v1/account/billing" => query == "expand=credits",
        "/v2/account/usage" => query.strip_prefix("start_time=").and_then(|q| q.strip_suffix("&sources=api"))
            .is_some_and(is_utc_month_start),
        _ => route == path,
    }
}

fn is_utc_month_start(value: &str) -> bool {
    timefmt::parse_iso(value).is_some_and(|timestamp| timefmt::utc_month_start(timestamp).1 == value)
}

pub fn fetch(id: &str) -> Result<Usage, String> {
    let account = account(id).ok_or("API source unavailable")?;
    let credential = read_key(id, account.key).ok_or("Add an API key in Usage setup")?;
    let key = &credential.key;
    let host = match id {
        "kimi-code" if std::env::var("KIMI_CODE_REGION").as_deref() == Ok("cn") => "api.kimi.com",
        "minimax" if std::env::var("MINIMAX_REGION").as_deref() == Ok("cn") => "api.minimaxi.com",
        _ => account.host,
    };
    let (header, authorization) = match account.auth {
        Auth::Bearer => ("Authorization", format!("Bearer {key}")),
        Auth::Raw => ("Authorization", key.clone()),
        Auth::XiApiKey => ("xi-api-key", key.clone()),
        Auth::Anthropic => ("x-api-key", key.clone()),
        Auth::Runway => ("Authorization", format!("Bearer {key}")),
        Auth::Fal => ("Authorization", format!("Key {key}")),
        Auth::XKey => ("x-key", key.clone()),
        Auth::Ideogram => ("Api-Key", key.clone()),
    };
    let mut headers = vec![(header, authorization.as_str()), ("Accept", "application/json")];
    match account.auth {
        Auth::Anthropic => {
            headers.push(("anthropic-version", "2026-10-21"));
            headers.push(("anthropic-beta", "analytics-usage-cost-2026-08-24"));
        }
        Auth::Runway => headers.push(("X-Runway-Version", "2024-11-06")),
        _ => (),
    }
    let path = match id {
        "openai-api" => format!("{}?start_time={}&limit=31", account.path, timefmt::utc_month_start(timefmt::now()).0),
        "anthropic-api" => format!("{}?starting_at={}", account.path, timefmt::utc_month_start(timefmt::now()).1),
        "fal-api" => format!("{}?expand=credits", account.path),
        "ideogram-api" => format!("{}?start_time={}&sources=api", account.path, timefmt::utc_month_start(timefmt::now()).1),
        "xai-api" => format!("/v1/billing/teams/{}/prepaid/balance", credential.account_id.ok_or("Add your team ID in Usage setup")?),
        _ => account.path.to_owned(),
    };
    let body = http::get(host, &path, &headers)
        .map_err(|error| match error {
            http::Error::Status(401 | 403) => "Check the API key and plan access in Usage setup".into(),
            http::Error::Status(404) if id == "ideogram-api" => "Use a key from your Ideogram organization admin".into(),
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
    Some(Limit { label: label.into(), reading: Reading::Balance(currency, cents as i64), max: None, resets_at: None })
}

fn spend(label: &str, units: f64) -> Option<Limit> {
    let cents = (units * 100.0).round();
    if !(-1.0e15..=1.0e15).contains(&cents) { return None; }
    Some(Limit { label: label.into(), reading: Reading::Spend(Currency::Usd, cents as i64), max: None, resets_at: None })
}

fn openai_cost(data: &Value) -> Vec<Limit> {
    fn total(data: &Value) -> Option<Limit> {
        if data["has_more"].as_bool()? { return None; }
        let mut total = 0.0;
        for day in data["data"].as_array()? {
            for row in day["results"].as_array()? {
                let amount = &row["amount"];
                if amount["currency"] != "usd" { return None; }
                total += number(&amount["value"])?;
            }
        }
        spend("This month", total)
    }
    total(data).into_iter().collect()
}

fn anthropic_cost(data: &Value) -> Vec<Limit> {
    fn total(data: &Value) -> Option<Limit> {
        if data["has_more"].as_bool()? { return None; }
        timefmt::parse_iso(data["data_refreshed_at"].as_str()?)?;
        let mut cents = 0.0;
        for row in data["data"].as_array()? {
            let cost = &row["cost"];
            if cost["currency"] != "USD" { return None; }
            cents += number(&cost["amount"])?;
        }
        spend("This month", cents / 100.0)
    }
    total(data).into_iter().collect()
}

fn runway(data: &Value) -> Vec<Limit> {
    credit_limit(&data["creditBalance"]).into_iter().collect()
}

fn stability(data: &Value) -> Vec<Limit> {
    credit_limit(&data["credits"]).into_iter().collect()
}

fn fal(data: &Value) -> Vec<Limit> {
    let credits = &data["credits"];
    if credits["currency"].as_str().is_none_or(|currency| !currency.eq_ignore_ascii_case("USD")) {
        return vec![];
    }
    number(&credits["current_balance"]).and_then(|units| balance("API credit balance", Currency::Usd, units))
        .into_iter().collect()
}

fn vercel(data: &Value) -> Vec<Limit> {
    [
        number(&data["balance"]).and_then(|units| balance("Gateway credit balance", Currency::Usd, units)),
        number(&data["total_used"]).and_then(|units| spend("Lifetime spend", units)),
    ].into_iter().flatten().collect()
}

fn tavily(data: &Value) -> Vec<Limit> {
    let account = &data["account"];
    let cap = number(&account["plan_limit"]).filter(|&n| n > 0.0);
    cap.zip(number(&account["plan_usage"]).filter(|&n| n >= 0.0))
        .map(|(cap, used)| Limit::percent("Plan credits", (used / cap * 100.0).min(100.0), None))
        .into_iter().collect()
}

fn firecrawl(data: &Value) -> Vec<Limit> {
    let credits = &data["data"];
    credit_limit(&credits["remainingCredits"]).map(|mut limit| {
        limit.resets_at = reset(&credits["billingPeriodEnd"]);
        limit
    }).into_iter().collect()
}

fn xai(data: &Value) -> Vec<Limit> {
    // The billing ledger records credit purchases as negative amounts.
    number(&data["total"]["val"]).and_then(|cents| balance("Prepaid API balance", Currency::Usd, -cents / 100.0))
        .into_iter().collect()
}

fn openrouter_key(data: &Value) -> Vec<Limit> {
    let key = &data["data"];
    let effective = &key["effective_budget"];
    let budget = number(&effective["remaining_usd"])
        .and_then(|amount| balance("Effective budget left", Currency::Usd, amount).map(|mut limit| {
            limit.resets_at = reset(&effective["resets_at"]);
            limit
        }))
        .or_else(|| number(&key["limit_remaining"]).and_then(|amount| balance("Key budget left", Currency::Usd, amount)));
    [
        budget,
        number(&key["usage_monthly"]).and_then(|units| spend("This month", units)),
    ].into_iter().flatten().collect()
}

fn elicit(data: &Value) -> Vec<Limit> {
    [
        number(&data["percentUsed"]).filter(|&used| used >= 0.0)
            .map(|used| Limit::percent("Research plan", used.min(100.0), reset(&data["periodEnd"]))),
        number(&data["extraUsage"]["spentUsdCents"]).and_then(|cents| spend("Extra usage", cents / 100.0)),
    ].into_iter().flatten().collect()
}

fn context7(data: &Value) -> Vec<Limit> {
    let member = &data["member"];
    let cap = number(&member["includedInPlan"]).filter(|&n| n > 0.0);
    [
        cap.zip(number(&member["requests"]).filter(|&n| n >= 0.0)).map(|(cap, used)| {
            Limit::percent("Monthly requests", (used / cap * 100.0).min(100.0), reset(&data["usageResetsAt"]))
        }),
        number(&data["teamspace"]["extraCostUsd"]).filter(|&cost| cost > 0.0 || data["plan"] == "payg")
            .and_then(|cost| spend("Monthly extra usage", cost)),
    ].into_iter().flatten().collect()
}

fn ideogram(data: &Value) -> Vec<Limit> {
    fn total(data: &Value) -> Option<Limit> {
        let mut usd = 0.0;
        for bucket in data["buckets"].as_array()? {
            for item in bucket["line_items"].as_array()? {
                if item["currency_code"] != "USD" { return None; }
                usd += number(&item["cost_total"])?;
            }
        }
        spend("This month", usd)
    }
    total(data).into_iter().collect()
}

fn luma(data: &Value) -> Vec<Limit> {
    number(&data["credit_balance"]).and_then(|cents| balance("API credit balance", Currency::Usd, cents / 100.0))
        .into_iter().collect()
}

fn credit_limit(value: &Value) -> Option<Limit> {
    let credits = number(value).filter(|n| (0.0..=1.0e12).contains(n))?;
    Some(Limit { label: "API credits".into(), reading: Reading::Credits(credits), max: None, resets_at: None })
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
        max: None,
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
    fn developer_reports_keep_spend_and_balances_distinct() {
        let responses = [
            ("openai-api", json!({"has_more":false,"data":[
                {"results":[{"amount":{"currency":"usd","value":1.002}}]},
                {"results":[{"amount":{"currency":"usd","value":0.237}}]}
            ]}), Reading::Spend(Currency::Usd, 124)),
            ("anthropic-api", json!({"has_more":false,"data_refreshed_at":"2026-12-08T05:00:00Z",
                "data":[{"cost":{"currency":"USD","amount":"234.6"}}]}), Reading::Spend(Currency::Usd, 235)),
            ("ideogram-api", json!({"buckets":[{"line_items":[]},{"line_items":[
                {"currency_code":"USD","cost_total":"1.122"}
            ]}]}), Reading::Spend(Currency::Usd, 112)),
            ("runway-api", json!({"creditBalance":80}), Reading::Credits(80.0)),
            ("stability-api", json!({"credits":1.234}), Reading::Credits(1.234)),
            ("bfl-api", json!({"credits":0}), Reading::Credits(0.0)),
            ("recraft-api", json!({"credits":1000}), Reading::Credits(1000.0)),
            ("luma-api", json!({"credit_balance":151}), Reading::Balance(Currency::Usd, 151)),
            ("fal-api", json!({"credits":{"currency":"USD","current_balance":-2.35}}), Reading::Balance(Currency::Usd, -235)),
            ("vercel-ai-gateway", json!({"balance":"95.50","total_used":"2.23"}), Reading::Balance(Currency::Usd, 9550)),
            ("xai-api", json!({"total":{"val":"-1000"}}), Reading::Balance(Currency::Usd, 1000)),
            ("firecrawl-api", json!({"success":true,"data":{"remainingCredits":21,"billingPeriodEnd":"2026-12-21T03:02:01Z"}}), Reading::Credits(21.0)),
            ("tavily-api", json!({"account":{"plan_limit":100,"plan_usage":5}}), Reading::PercentUsed(5.0)),
            ("elicit-api", json!({"percentUsed":12,"periodEnd":"2026-12-21T03:02:01Z"}), Reading::PercentUsed(12.0)),
            ("context7-api", json!({"member":{"includedInPlan":0,"requests":12},"plan":"payg",
                "teamspace":{"extraCostUsd":1.84}}), Reading::Spend(Currency::Usd, 184)),
            ("openrouter-key", json!({"data":{"effective_budget":{"remaining_usd":15.00},"limit_remaining":20.00,
                "usage_monthly":7.25}}), Reading::Balance(Currency::Usd, 1500)),
        ];
        for (id, response, expected) in responses {
            let parse = account(id).unwrap().parse;
            let limits = parse(&response);
            assert!(limits.first().is_some_and(|limit| limit.reading == expected), "Wrong metric for {id}");
            assert!(parse(&json!({})).is_empty(), "Missing data looked like real usage for {id}");
        }
        assert!(openai_cost(&json!({"has_more":true,"data":[]})).is_empty());
        assert!(openai_cost(&json!({"has_more":false,"data":[{"results":[{"amount":{"currency":"eur","value":5}}]}]})).is_empty());
        assert!(anthropic_cost(&json!({"has_more":false,"data_refreshed_at":null,"data":[]})).is_empty());
    }

    #[test]
    fn requests_are_limited_to_documented_reporting_paths() {
        assert!(serves("api.openai.com", "/v1/organization/costs?start_time=1796083200&limit=31"));
        assert!(!serves("api.openai.com", "/v1/organization/costs?start_time=1796083200&extra=yes&limit=31"));
        assert!(!serves("api.openai.com", "/v1/responses"));
        assert!(serves("api.anthropic.com", "/v1/organizations/analytics/cost?starting_at=2026-12-01T00:00:00Z"));
        assert!(!serves("api.anthropic.com", "/v1/organizations/analytics/cost?starting_at=2026-12-05T00:00:00Z"));
        assert!(serves("api.ideogram.ai", "/v2/account/usage?start_time=2026-12-01T00:00:00Z&sources=api"));
        assert!(!serves("api.ideogram.ai", "/v2/account/usage?start_time=2026-12-01T00:00:00Z&sources=app"));
        assert!(serves("api.fal.ai", "/v1/account/billing?expand=credits"));
        assert!(!serves("api.fal.ai", "/v1/account/billing"));
        assert!(serves("management-api.x.ai", "/v1/billing/teams/team-123_ok/prepaid/balance"));
        assert!(!serves("management-api.x.ai", "/v1/billing/teams/team-123/prepaid/top-up"));
        assert!(!serves("management-api.x.ai", "/v1/billing/teams/%2e%2e/prepaid/balance"));
        assert!(!serves("management-api.x.ai", "/v1/billing/teams/a/b/prepaid/balance"));
        assert!(!serves("external.api.recraft.ai.fake.test", "/v1/users/me"));
    }

    #[test]
    fn team_credentials_are_validated_and_legacy_keys_still_decode() {
        assert_eq!(decode_credential("deepseek-api", "old-key".into()).unwrap().key, "old-key");
        assert_eq!(decode_credential("xai-api", "management-key\nvalid-team".into()).unwrap().account_id.as_deref(), Some("valid-team"));
        assert!(decode_credential("xai-api", "management-key".into()).is_none());
        assert!(decode_credential("xai-api", "management-key\npath/../inject".into()).is_none());
    }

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
