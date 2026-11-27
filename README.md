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
