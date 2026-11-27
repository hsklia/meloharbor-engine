//! Credential-free checks of the actual Linux transport, including anisette WSS.
use std::time::Duration;
use isideload::{auth::grandslam::GrandSlam, harbor_transport};
use serde_json::json;
use crate::{Args, fail::{Fail, Result}, preflight, ui, web};

fn event(n: usize, kind: &str, code: Option<u16>) {
    web::send(json!({"t":"network_test", "n":n, "kind":kind, "code":code.map(|v|v.to_string())}));
}
fn checked(n: usize, ok: bool, code: Option<u16>) -> Result<()> {
    event(n, if ok { "passed" } else { "failed" }, code);
    if ok { Ok(()) } else { Err(Fail::known("Network route test failed. Check the numbered result.")) }
}
pub async fn run(args: &Args) -> Result<()> {
    ui::plan(&["Network route test"], 1);
    for n in 1..=6 {
        event(n, "started", None);
        match n {
            1 | 6 => checked(n, tokio::time::timeout(Duration::from_secs(60), preflight::transport_device(args)).await.is_ok_and(|r|r.is_ok()), None)?,
            2..=4 => {
                let client = GrandSlam::build_reqwest_client(false)
                    .map_err(|_| Fail::known("Network transport unavailable"))?;
                let url = match n {
                    2 => "https://gsa.apple.com/grandslam/GsService2/lookup",
                    3 => "https://developerservices2.apple.com/services/QH65B2/listTeams.action",
                    _ => "https://new.ani.sidestore.io/v3/client_info",
                };
                let result = client.get(url).timeout(Duration::from_secs(25)).send().await;
                let code = result.as_ref().ok().map(|r| r.status().as_u16());
                // Apple endpoints need no credentials here. 401/403 proves an HTTP
                // response, not authenticated access; record its exact status.
                checked(n, result.is_ok() && (n != 4 || code == Some(200)), code)?;
            }
            5 => {
                let result = tokio::time::timeout(Duration::from_secs(30),
                    harbor_transport::websocket("wss://new.ani.sidestore.io/v3/provisioning_session")).await;
                if let Ok(Ok(mut ws)) = result {
                    let _ = ws.close(None).await;
                    checked(n, true, Some(101))?;
                } else { checked(n, false, None)?; }
            }
            _ => unreachable!(),
        }
    }
    ui::finish("Network checks completed", &["No Apple login, certificate, profile or installation request was made."]);
    Ok(())
}
