//! Credential-free checks of the actual Linux transport, including anisette WSS.
use std::time::Duration;
use isideload::{auth::grandslam::GrandSlam, harbor_transport};
use serde_json::json;
use crate::{Args, fail::{Fail, Result}, preflight, ui, web};

fn event(n: usize, kind: &str, code: Option<u16>, category: &str) {
    web::send(json!({"t":"network_test", "n":n, "kind":kind, "code":code.map(|v|v.to_string()), "text":category}));
}
fn checked(n: usize, ok: bool, code: Option<u16>, category: &str) -> bool {
    event(n, if ok { "passed" } else { "failed" }, code, category);
    ok
}
fn category(raw: &str, timed_out: bool) -> &'static str {
    let raw = raw.to_ascii_lowercase();
    if timed_out || raw.contains("timed out") { "timeout" }
    else if ["certificate", "unknownissuer", "unknown issuer", "tls", "ssl"].iter().any(|v|raw.contains(v)) { "tls" }
    else if raw.contains("407") { "proxy_auth" }
    else if raw.contains("proxy") || raw.contains("tunnel") { "proxy_connect" }
    else if raw.contains("dns") || raw.contains("resolve") { "dns" }
    else { "connection" }
}
pub async fn run(args: &Args) -> Result<()> {
    ui::plan(&["Network route test"], 1);
    let mut success = true;
    let mut transport = "proxy_missing";
    for n in 1..=6 {
        if n == 2 { transport = harbor_transport::listener_status().await; }
        let initial = if n == 2 { transport } else { "none" };
        event(n, "started", None, initial);
        if (2..=5).contains(&n) && transport != "proxy_ready" {
            success &= checked(n, false, None, transport); continue;
        }
        match n {
            1 | 6 => success &= checked(n, tokio::time::timeout(Duration::from_secs(60), preflight::transport_device(args)).await.is_ok_and(|r|r.is_ok()), None, "local"),
            2..=4 => {
                let client = match GrandSlam::build_reqwest_client(false) {
                    Ok(client) => client,
                    Err(_) => { success &= checked(n, false, None, "configuration"); continue; }
                };
                let url = match n {
                    2 => "https://gsa.apple.com/grandslam/GsService2/lookup",
                    3 => "https://developerservices2.apple.com/services/QH65B2/listTeams.action",
                    _ => "https://new.ani.sidestore.io/v3/client_info",
                };
                let result = client.get(url).timeout(Duration::from_secs(25)).send().await;
                let code = result.as_ref().ok().map(|r| r.status().as_u16());
                // Apple endpoints need no credentials here. 401/403 proves an HTTP
                // response, not authenticated access; record its exact status.
                let reason = match result.as_ref() {
                    Ok(_) => if n == 4 && code != Some(200) { "http" } else { "none" },
                    Err(error) => category(&format!("{error:?}"), error.is_timeout()),
                };
                success &= checked(n, result.is_ok() && (n != 4 || code == Some(200)), code, reason);
            }
            5 => {
                let result = tokio::time::timeout(Duration::from_secs(30),
                    harbor_transport::websocket("wss://new.ani.sidestore.io/v3/provisioning_session")).await;
                if let Ok(Ok(mut ws)) = result {
                    let _ = ws.close(None).await;
                    success &= checked(n, true, Some(101), "none");
                } else {
                    let reason = if result.is_err() { "timeout" } else { "websocket" };
                    success &= checked(n, false, None, reason);
                }
            }
            _ => unreachable!(),
        }
    }
    if !success { return Err(Fail::known("Network route test failed. Check the numbered result.")); }
    ui::finish("Network checks completed", &["No Apple login, certificate, profile or installation request was made."]);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn diagnostic_categories_never_include_the_input_error() {
        assert_eq!(category("request: private-config", true), "timeout");
        assert_eq!(category("InvalidCertificate UnknownIssuer secret", false), "tls");
        assert_eq!(category("proxy CONNECT 407 private", false), "proxy_auth");
        assert_eq!(category("tunnel closed private", false), "proxy_connect");
        assert_eq!(category("resolve DNS private", false), "dns");
        assert_eq!(category("arbitrary sensitive body", false), "connection");
    }
}
