//! Managed installation protocol. Receipts contain no passwords, tokens, UDIDs or signing keys.
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use apple_codesign_quick::ProvisioningProfile;
use serde::Serialize;
use sha2::{Digest, Sha256};
use crate::{Args, account, fail::{Fail, Result}, sign::Signed};

pub fn configure(args: &Args) { crate::web::set_unattended(args.unattended); }
pub fn needs_user() { crate::web::mark_requires_user(); }
pub fn now() -> u64 { SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs() }
pub fn account_key(email: &str) -> String { hex::encode(Sha256::digest(email.trim().to_lowercase().as_bytes())) }
pub fn bound_account(args: &Args) -> Result<Option<String>> {
    if let Some(key) = &args.account_key {
        return crate::saved::list(&args.home).into_iter().find(|email| account_key(email) == *key)
            .map(Some).ok_or_else(|| { needs_user(); Fail::known("The saved Apple account needs attention.") });
    }
    Ok(None)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Receipt {
    schema: u32,
    request_id: String,
    status: String,
    #[serde(skip_serializing_if="Option::is_none")]
    reason: Option<String>,
    #[serde(skip_serializing_if="Option::is_none")]
    installation: Option<Installation>,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Installation {
    pub bundle_id: String,
    pub name: String,
    pub version: Option<String>,
    pub team_id: String,
    pub account_key: String,
    pub expires_at: u64,
    pub installed_at: u64,
}

/// Use the earliest actual Apple profile expiry, including app extensions.
pub fn inspect(signed: &Signed, session: &account::Session, args: &Args) -> Result<Installation> {
    if args.expected_bundle.as_ref().is_some_and(|id| id != &signed.bundle_id) {
        return Err(Fail::known("Renewal would change the installed application's identity."));
    }
    let mut profiles = vec![signed.app_dir.join("embedded.mobileprovision")];
    collect_extensions(&signed.app_dir, &mut profiles, 0)?;
    let mut expiry = u64::MAX;
    for path in profiles {
        let data = std::fs::read(path).map_err(|_| Fail::known("The signed provisioning profile is missing."))?;
        let profile = ProvisioningProfile::parse(&data).map_err(|_| Fail::known("The signed provisioning profile is invalid."))?;
        if profile.team_id() != session.team_id { return Err(Fail::known("The provisioning profile belongs to another team.")); }
        let date = profile.plist().get("ExpirationDate").and_then(|v| v.as_date())
            .ok_or_else(|| Fail::known("The profile has no expiry date."))?;
        let time: SystemTime = date.into();
        let seconds = time.duration_since(UNIX_EPOCH).map_err(|_| Fail::known("The profile has expired."))?.as_secs();
        expiry = expiry.min(seconds);
    }
    if expiry <= now() { return Err(Fail::known("Apple returned an expired provisioning profile.")); }
    if args.previous_expiry.is_some_and(|old| expiry <= old) {
        return Err(Fail::known("Apple did not extend the provisioning profile; the existing installation is preserved."));
    }
    Ok(Installation { bundle_id:signed.bundle_id.clone(), name:signed.name.clone(), version:signed.version.clone(),
        team_id:session.team_id.clone(), account_key:session.account_key.clone(), expires_at:expiry, installed_at:0 })
}
fn collect_extensions(bundle: &Path, paths: &mut Vec<PathBuf>, depth: usize) -> Result<()> {
    if depth > 8 || paths.len() > 256 { return Err(Fail::known("Too many nested app extensions.")); }
    for container in ["PlugIns", "Extensions", "Watch", "AppClips"] {
    let directory = bundle.join(container);
    if !directory.exists() { continue; }
    for entry in std::fs::read_dir(directory).map_err(|_| Fail::known("Cannot inspect app extensions."))? {
        let path = entry.map_err(|_| Fail::known("Cannot inspect app extensions."))?.path();
        if matches!(path.extension().and_then(|s|s.to_str()), Some("appex" | "app")) {
            if !std::fs::symlink_metadata(&path).map_err(|_| Fail::known("Cannot inspect app extensions."))?.file_type().is_dir() {
                return Err(Fail::known("An app extension has an invalid filesystem entry."));
            }
            paths.push(path.join("embedded.mobileprovision"));
            collect_extensions(&path, paths, depth+1)?;
        }
    }
    }
    Ok(())
}
pub fn installed(args: &Args, mut installation: Installation) -> Result<()> {
    installation.installed_at = now();
    write(args, "installed", Some(installation), None)
}
pub fn failed(args: &Args, failure: &Fail) {
    let status = if crate::web::requires_user() { "needsUser" } else { "failed" };
    let reason = if failure.advice.contains("did not extend") { "profileNotExtended" }
        else if failure.advice.contains("identity") || failure.advice.contains("another team") { "identityMismatch" }
        else if failure.advice.contains("profile") && failure.known { "invalidProfile" }
        else if failure.by_user { "cancelled" } else { "unknown" };
    let _ = write(args, status, None, Some(reason.into()));
}
fn write(args: &Args, status: &str, installation: Option<Installation>, reason: Option<String>) -> Result<()> {
    let Some(path) = &args.receipt else { return Ok(()) };
    let receipt = Receipt { schema:2, request_id:args.request_id.clone().unwrap_or_default(), status:status.into(), installation, reason };
    let bytes = serde_json::to_vec(&receipt).map_err(|_| Fail::known("Cannot encode installation result."))?;
    let temporary = path.with_extension("candidate");
    std::fs::write(&temporary, bytes).map_err(|_| Fail::known("Cannot save installation result."))?;
    std::fs::rename(temporary, path).map_err(|_| Fail::known("Cannot commit installation result."))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn account_binding_is_case_insensitive_but_not_interchangeable() {
        assert_eq!(account_key(" A@EXAMPLE.COM "), account_key("a@example.com"));
        assert_ne!(account_key("a@example.com"), account_key("b@example.com"));
    }
    #[test] fn result_contains_only_public_installation_metadata() {
        let receipt = Receipt { schema:2, request_id:"test".into(), status:"installed".into(), reason:None,
            installation:Some(Installation { bundle_id:"com.example.app".into(),name:"Example".into(),version:None,
                team_id:"TEAM".into(),account_key:account_key("a@example.com"),expires_at:1,installed_at:1 }) };
        let text = serde_json::to_string(&receipt).unwrap();
        assert!(!text.contains("a@example.com"));
        for field in ["password", "token", "privateKey", "udid"] { assert!(!text.contains(field)); }
    }
}
