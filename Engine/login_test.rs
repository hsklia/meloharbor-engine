//! A fresh, read-only authentication attempt. No device, IPA, certificate or
//! provisioning API is reachable from this command. Only anisette identity is
//! retained locally; developer sessions and passwords are never saved here.
use std::sync::{Arc, atomic::{AtomicBool, Ordering}};
use isideload::{
    anisette::{remote_v3::RemoteV3AnisetteProvider, AnisetteProvider},
    auth::apple_account::{AppleAccount, TwoFactorCallbackParams, DEVICE_CODE_UNCONFIRMED, PHONE_CODE_REFUSED},
    dev::{developer_session::DeveloperSession, teams::TeamsApi},
    util::fs_storage::FsStorage,
};
use serde_json::json;
use crate::{account, error_text::report_text, fail::{Fail, Result}, ui, web, Args};

pub const SERVER: &str = "https://new.ani.sidestore.io";

fn event(stage: usize, state: &str, category: &str, code: Option<i32>) {
    web::send(json!({"t":"auth_test", "n":stage, "kind":state, "text":category,
        "code":code.map(|n| n.to_string())}));
}

// Raw errors can contain account data and URLs. Emit only a fixed category and
// a number immediately following an explicit protocol error prefix.
fn safe_error(raw: &str) -> (&'static str, Option<i32>) {
    let lower = raw.to_lowercase();
    let category = if lower.contains("timed out") || lower.contains("timeout") { "timeout" }
        else if lower.contains("certificate") || lower.contains("tls") { "tls" }
        else if lower.contains("connect") || lower.contains("dns") || lower.contains("sending request") { "connection" }
        else if lower.contains("429") { "rate_limited" }
        else if lower.contains("password") || lower.contains("-20101") || lower.contains("-22406") { "identity" }
        else if lower.contains("cancel") || lower.contains("abort") { "cancelled" }
        else { "service" };
    let code = ["developer error ", "http status client error (", "http status server error (", "http status ", "error code: "]
        .iter().find_map(|prefix| lower.split_once(prefix).and_then(|(_, rest)| {
            let number: String = rest.chars().take_while(|c| c.is_ascii_digit() || *c == '-').collect();
            number.parse::<i32>().ok().filter(|n| (-100_000..=100_000).contains(n))
        }));
    (category, code)
}

fn challenge_notice(params: &TwoFactorCallbackParams) -> (&'static str, Option<i32>) {
    match params.last_error.as_deref() {
        Some(DEVICE_CODE_UNCONFIRMED) => ("notification_unconfirmed", Some(403)),
        Some(PHONE_CODE_REFUSED) => ("phone_refused", Some(403)),
        _ => ("none", None),
    }
}

fn login_failure_stage(callback_seen: bool, raw: &str) -> usize {
    if callback_seen || raw.to_lowercase().contains("2fa") { 4 } else { 3 }
}

fn failed(stage: usize, raw: String) -> Fail {
    let (category, code) = safe_error(&raw);
    event(stage, "failed", category, code);
    Fail::known("Apple sign-in test failed. Check the test result before trying again.")
}

pub async fn run(args: &Args) -> Result<()> {
    ui::plan(&["Apple sign-in test"], 1);
    ui::step(1, "Apple sign-in test; no local VPN, signing or installation");
    let email = account::ask_email().unwrap_or_default().trim().to_lowercase();
    if email.is_empty() { return Err(Fail::by_user("No Apple Account given.")); }
    let password = account::ask_password()?;
    // Separate from installation state. Reuse this SAME anisette identity for
    // both network conditions; never reset it automatically on a failed test.
    let storage = args.home.join("login-test-anisette");
    std::fs::create_dir_all(&storage).map_err(|_| Fail::known("Cannot prepare the sign-in test."))?;
    event(1, "started", "none", None);
    let anisette = RemoteV3AnisetteProvider::new(SERVER,
        Box::new(FsStorage::new(storage)), "0".into())
        .map_err(|e| failed(1, report_text(&e)))?;
    // Test the actual anisette client-info endpoint before the combined builder.
    anisette.get_client_info().await.map_err(|e| failed(1, report_text(&e)))?;
    event(1, "passed", "none", None);
    event(2, "started", "none", None);
    let mut account = AppleAccount::builder(&email).anisette_provider(anisette)
        .build().await.map_err(|e| failed(2, report_text(&e)))?;
    event(2, "passed", "none", None);
    event(3, "started", "none", None);
    if account.anisette_generator.runs_android_adi().await {
        return Err(failed(3, "error code: -80046".into()));
    }
    account.anisette_generator.require_current_mac_identity().await;
    let used_second_factor = AtomicBool::new(false);
    account.login(&password, |params| {
        used_second_factor.store(true, Ordering::Relaxed);
        let (notice, code) = challenge_notice(&params);
        event(4, "started", notice, code);
        account::two_factor(params)
    }).await.map_err(|e| {
        let raw = report_text(&e);
        failed(login_failure_stage(used_second_factor.load(Ordering::Relaxed), &raw), raw)
    })?;
    drop(password);
    if used_second_factor.load(Ordering::Relaxed) { event(4, "passed", "none", None); }
    event(3, "passed", "none", None);
    event(5, "started", "none", None);
    let token = account.get_app_token("xcode.auth").await.map_err(|e| failed(5, report_text(&e)))?;
    let adsid = account.spd.as_ref().and_then(|s| s.get("adsid"))
        .and_then(|v| v.as_string()).ok_or_else(|| failed(5, "missing account response".into()))?.to_string();
    event(5, "passed", "none", None);
    event(6, "started", "none", None);
    let mut dev = DeveloperSession::new(token, adsid,
        Arc::clone(&account.grandslam_client), account.anisette_generator.clone());
    // Listing teams is read-only. Do not select a team or create a sideloader.
    dev.list_teams().await.map_err(|e| failed(6, report_text(&e)))?;
    event(6, "passed", "none", None);
    ui::done("Fresh authentication and developer access confirmed");
    ui::finish("Apple sign-in test passed", &["No certificate, profile or app was created."]);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reports_protocol_numbers_without_arbitrary_account_data() {
        assert_eq!(safe_error("HTTP status client error (429 Too Many Requests) for secret@example.com"), ("rate_limited", Some(429)));
        assert_eq!(safe_error("Developer error 2160: secret@example.com"), ("service", Some(2160)));
        assert_eq!(safe_error("code 123456 password user@example.com"), ("identity", None));
        assert_eq!(safe_error("error sending request: TLS certificate"), ("tls", None));
        assert_eq!(safe_error("Trusted device 2FA request failed with http status 503: private body"), ("service", Some(503)));
    }
    #[test]
    fn notification_refusal_is_distinct_from_waiting_or_delivery() {
        let mut params = TwoFactorCallbackParams { unknown:false, voice:false, sms:false,
            numbers:Vec::new(), selected_number_id:None, last_error:Some(DEVICE_CODE_UNCONFIRMED.into()) };
        assert_eq!(challenge_notice(&params), ("notification_unconfirmed", Some(403)));
        params.last_error = None;
        assert_eq!(challenge_notice(&params), ("none", None));
        params.last_error = Some("arbitrary private response".into());
        assert_eq!(challenge_notice(&params), ("none", None));
        assert_eq!(login_failure_stage(false, "Failed to complete trusted device 2FA"), 4);
        assert_eq!(login_failure_stage(false, "Initial login failed"), 3);
    }
}
