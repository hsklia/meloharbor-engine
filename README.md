# MeloHarbor managed installation engine

A narrowly patched build of [siboot by FrizzleM](https://github.com/FrizzleM/siboot),
pinned to `117cb3b993d07b63b64fd9fd6652ee36f1d85219`, for a native iOS host with its
own Linux interpreter and local networking adapter.

This repository distributes the **Linux engine**, not an iOS application. It does
not contain Apple credentials, pairing records, certificates or private signing keys.

Changes from upstream:

- Keep pairing credentials inside the host when installing a custom IPA.
- Write a versioned result only after installation_proxy acknowledges installation.
- Read real provisioning-profile expiration, including nested app extensions.
- Bind renewal to the original account, developer team and signed bundle identity.
- Reject renewal when Apple has not issued a later profile expiration.
- Unattended mode cancels prompts instead of requesting a password, pairing or
  certificate-revocation decision in the background.

Build on an ARM64 Docker host with `sh build.sh`. The builder image and source
revisions are pinned. A release asset is a static AArch64 Linux executable, intended
for an interpreter such as iSH; it is not a native iOS Mach-O executable.

## Host protocol

```
siboot --web --plain --ipa /path/source.ipa \
  --receipt /path/result.json --request-id UUID
```

For renewal also pass `--account-key SHA256 --expected-team TEAM_ID
--expected-bundle BUNDLE_ID --previous-expiry UNIX_SECONDS`; `--unattended` refuses
interactive requests. The host must validate the receipt's request ID, identity,
account binding and actual expiry before changing its stored installation state.

## Provenance and permissions

Original pipeline and dependencies are by FrizzleM and their respective authors.
The modified source is supplied as a patch plus `Engine/harbor.rs`. Retain the
upstream license notices; **this repository does not relicense upstream code**.
The SideInstaller dependency's license is included verbatim. Permission for the
intended distribution is managed by the project owner.

Native-device pairing, installation and repeated seven-day refresh still require
physical-device testing. A compiled release is not a claim of App Store approval
or guaranteed background execution; iOS controls background scheduling.

## Controlled authentication test

Run `siboot login-test --web --plain` to perform exactly one fresh login using
`https://new.ani.sidestore.io`, without device discovery, a local VPN, an IPA,
signing or installation. Developer sessions are neither reused nor saved; only
a separate local anisette identity is retained between network comparisons.
The last operation is read-only `listTeams`; no team is selected. Password and
2FA entry use the existing local capability-protected web session.

Structured `auth_test` events carry stage 1-6, `started`/`passed`/`failed`, a fixed
category and optional numeric protocol error. Raw library errors and logs are
not emitted by this command. A host must require stage 6 success, the finish
event and exit code zero before confirming success. Compare the same account,
engine and server on both networks. A network-dependent failure alone does not
identify which party blocks or refuses the requests.

## Trusted-device notification request

A 2FA code prompt advertises `devices: true` only when it accepts a manual
`{"id": PROMPT_ID, "devices": true}` answer. This becomes the authentication
library's `SendToDevices` response inside the existing login; the library then
requests the trusted-device notification. No automatic resend is introduced.

The exact known bare-403 notification refusal is emitted as a safe stage-4
`notification_unconfirmed` diagnostic and a numeric 403. A waiting prompt is
not evidence that Apple delivered an Allow popup. The contradictory sent hint
is suppressed after that refusal. Physical delivery remains unverified.

## Apple transport protocol 1

The native host may supply HARBOR_APPLE_PROXY as a per-process authenticated loopback HTTP proxy URL. It must remain in memory. Only Apple HTTPS and the eight pinned anisette hosts use it; local sockets and downloads retain their routes. The anisette WebSocket uses CONNECT followed by the original WSS TLS verification. Eligible requests do not fall back to direct on proxy failure. The optional network-test command checks public endpoints and local device reachability without credentials or provisioning mutations. The native Xray library belongs in the signed host, not this Linux release.
