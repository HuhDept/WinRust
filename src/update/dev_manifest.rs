//! Ed25519 signature-first verification for Developer Channel manifests (no `crate::` imports so it runs as a `[[test]]`).
use ed25519_dalek::{Signature, Verifier, VerifyingKey};
use winrust_common::dev_updates::{Arch, DevManifest, dev_key_configured, parse_dev_manifest_body};

fn unhex(s: &str) -> Option<Vec<u8>> {
    if !s.len().is_multiple_of(2) { return None; }
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(s.get(i..i + 2)?, 16).ok()).collect()
}

/// Verifies the Developer Channel Ed25519 signature FIRST, then parses and binds channel/arch/commit/run/asset.
/// Never accepts the Stable release key (`update-key.pub` is kept completely separate).
pub(crate) fn verify_dev_manifest(text: &[u8], sig_hex: &str, key_hex: &str, want_arch: Arch) -> Result<DevManifest, String> {
    if !dev_key_configured(key_hex) {
        return Err("developer signing key is not configured".into());
    }
    let key_bytes: [u8; 32] = unhex(key_hex.trim()).and_then(|k| k.try_into().ok()).ok_or("bad developer public key")?;
    let key = VerifyingKey::from_bytes(&key_bytes).map_err(|_| "bad developer public key")?;
    let sig_bytes: [u8; 64] = unhex(sig_hex.trim()).and_then(|s| s.try_into().ok()).ok_or("bad developer signature format")?;
    key.verify(text, &Signature::from_bytes(&sig_bytes))
        .map_err(|_| "developer signature does not match")?;
    let body = std::str::from_utf8(text).map_err(|_| "developer manifest is not UTF-8")?;
    parse_dev_manifest_body(body, want_arch).map_err(|e| e.message())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};

    fn hex(b: &[u8]) -> String { b.iter().map(|x| format!("{x:02x}")).collect() }

    const BODY: &str = "winrust-dev-manifest 1\nchannel dev\nversion v0.9.0\n\
        commit 0123456789abcdef0123456789abcdef01234567\nrun_id 555\nrun_number 100\n\
        arch x64\naaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa WinRust-x64.exe\n";

    #[test]
    fn verifies_signature_first_and_rejects_wrong_key_tamper_and_unconfigured() {
        let dev_sk = SigningKey::from_bytes(&[11; 32]);
        let stable_sk = SigningKey::from_bytes(&[22; 32]);
        let dev_pk = hex(dev_sk.verifying_key().as_bytes());
        let sig = hex(&dev_sk.sign(BODY.as_bytes()).to_bytes());
        let stable_sig = hex(&stable_sk.sign(BODY.as_bytes()).to_bytes());

        let m = verify_dev_manifest(BODY.as_bytes(), &sig, &dev_pk, Arch::X64).unwrap();
        assert_eq!((m.run_id, m.run_number, m.arch), (555, 100, Arch::X64));
        assert!(verify_dev_manifest(BODY.as_bytes(), &sig, "", Arch::X64).is_err());
        assert!(verify_dev_manifest(BODY.as_bytes(), &stable_sig, &dev_pk, Arch::X64).is_err());
        assert!(verify_dev_manifest(BODY.replace("100", "101").as_bytes(), &sig, &dev_pk, Arch::X64).is_err());
        assert!(verify_dev_manifest(BODY.as_bytes(), &sig, &dev_pk, Arch::Arm64).is_err());
    }
}
