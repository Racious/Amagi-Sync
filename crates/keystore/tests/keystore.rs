//! 金鑰保存測試：檔案寫在暫存目錄，以目前 Windows 使用者的 DPAPI 加密；不寫入系統認證管理員。

use amagi_crypto::DeviceSecret;
use amagi_keystore::*;

#[test]
fn init_load_and_never_overwrite() {
    let tmp = tempfile::tempdir().unwrap();
    let ks = KeyStore::new(tmp.path());
    assert!(!ks.is_initialized());
    assert!(matches!(
        ks.load_device(),
        Err(KeyStoreError::NotInitialized)
    ));
    let public = ks.init_device().unwrap();
    assert!(ks.is_initialized());
    let loaded = ks.load_device().unwrap();
    assert_eq!(loaded.public(), public);
    let t = ks.load_trust().unwrap();
    assert_eq!(t.devices, vec![public.clone()]);
    assert!(t.recovery.is_empty());
    // 第二次初始化不得覆蓋既有金鑰
    assert!(matches!(
        ks.init_device(),
        Err(KeyStoreError::AlreadyInitialized)
    ));
    assert_eq!(ks.load_device().unwrap().public(), public);
}

#[test]
fn files_contain_no_plaintext_secret() {
    let tmp = tempfile::tempdir().unwrap();
    let ks = KeyStore::new(tmp.path());
    let public = ks.init_device().unwrap();
    let secret = ks.load_device().unwrap().to_secret_string();
    for name in ["device.dpapi", "trust.dpapi"] {
        let bytes = std::fs::read(tmp.path().join(name)).unwrap();
        let text = String::from_utf8_lossy(&bytes);
        for needle in [
            "AMAGI-DEVICE-SECRET",
            "AGE-SECRET-KEY",
            public.device_id.as_str(),
            public.age_recipient.as_str(),
        ] {
            assert!(!text.contains(needle), "{name} 含明文 {needle}");
        }
        for line in secret.lines().filter(|l| l.len() > 16) {
            assert!(!text.contains(line), "{name} 含祕密金鑰內容");
        }
    }
    // 沒有殘留暫存檔
    let names: Vec<_> = std::fs::read_dir(tmp.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().to_string())
        .collect();
    assert_eq!(names.len(), 2, "{names:?}");
}

#[test]
fn tampered_files_are_rejected() {
    let tmp = tempfile::tempdir().unwrap();
    let ks = KeyStore::new(tmp.path());
    ks.init_device().unwrap();
    for name in ["device.dpapi", "trust.dpapi"] {
        let p = tmp.path().join(name);
        let orig = std::fs::read(&p).unwrap();
        let mut bad = orig.clone();
        let n = bad.len();
        bad[n - 5] ^= 1;
        std::fs::write(&p, &bad).unwrap();
        let r = if name == "device.dpapi" {
            ks.load_device().map(|_| ())
        } else {
            ks.load_trust().map(|_| ())
        };
        assert!(
            matches!(r, Err(KeyStoreError::Unprotect(_))),
            "{name}：{r:?}"
        );
        std::fs::write(&p, &orig).unwrap();
    }
    assert!(ks.load_device().is_ok() && ks.load_trust().is_ok());
}

#[test]
fn pairing_requires_matching_fingerprint() {
    let tmp = tempfile::tempdir().unwrap();
    let ks = KeyStore::new(tmp.path());
    ks.init_device().unwrap();
    let peer = DeviceSecret::generate().public();
    let other = DeviceSecret::generate().public();

    assert!(matches!(
        ks.add_device(&peer, &other.fingerprint()),
        Err(KeyStoreError::FingerprintMismatch)
    ));
    assert!(matches!(
        ks.add_device(&peer, ""),
        Err(KeyStoreError::FingerprintMismatch)
    ));
    assert_eq!(ks.load_trust().unwrap().devices.len(), 1);

    // 使用者輸入時大小寫、空白、連字號不拘
    let typed = peer.fingerprint().to_lowercase().replace('-', " ");
    ks.add_device(&peer, &typed).unwrap();
    assert_eq!(ks.load_trust().unwrap().devices.len(), 2);
    assert!(matches!(
        ks.add_device(&peer, &peer.fingerprint()),
        Err(KeyStoreError::AlreadyTrusted)
    ));

    // 格式錯誤的公鑰
    let mut broken = other.clone();
    broken.verify_key = "00".repeat(32);
    assert!(ks.add_device(&broken, &broken.fingerprint()).is_err());
}

#[test]
fn revoke_and_recovery_key() {
    let tmp = tempfile::tempdir().unwrap();
    let ks = KeyStore::new(tmp.path());
    let me = ks.init_device().unwrap();
    let peer = DeviceSecret::generate().public();
    ks.add_device(&peer, &peer.fingerprint()).unwrap();

    assert!(matches!(
        ks.revoke_device(&me.device_id),
        Err(KeyStoreError::CannotRevokeSelf)
    ));
    ks.revoke_device(&peer.device_id).unwrap();
    let t = ks.load_trust().unwrap();
    assert_eq!(t.devices, vec![me.clone()]);
    // D16：撤銷的公鑰保留作歷史驗證，且不能再以同一裝置重新加入
    assert_eq!(t.revoked, vec![peer.clone()]);
    assert!(matches!(
        ks.add_device(&peer, &peer.fingerprint()),
        Err(KeyStoreError::AlreadyTrusted)
    ));
    assert!(matches!(
        ks.revoke_device(&peer.device_id),
        Err(KeyStoreError::UnknownDevice)
    ));

    let (rpub, rsecret) = ks.create_recovery_key().unwrap();
    let t = ks.load_trust().unwrap();
    assert_eq!(t.recovery, vec![rpub.clone()]);
    assert!(!t.devices.contains(&rpub), "復原金鑰不得成為可簽章裝置");
    // 祕密可還原成同一把金鑰，且未寫入本機任何檔案
    let restored = DeviceSecret::from_secret_string(&rsecret).unwrap();
    assert_eq!(restored.public(), rpub);
    for e in std::fs::read_dir(tmp.path()).unwrap() {
        let bytes = std::fs::read(e.unwrap().path()).unwrap();
        assert!(!String::from_utf8_lossy(&bytes).contains("AGE-SECRET-KEY"));
    }
}
