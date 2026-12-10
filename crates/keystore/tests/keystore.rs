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

// ───────────── D20：信任清單檔的匯入規則 ─────────────

/// 兩個獨立的 keystore（A、B）；回傳 (目錄, A, B, A 的公開, B 的公開)。
fn two_stores() -> (
    tempfile::TempDir,
    KeyStore,
    KeyStore,
    amagi_crypto::DevicePublic,
    amagi_crypto::DevicePublic,
) {
    let tmp = tempfile::tempdir().unwrap();
    let a = KeyStore::new(&tmp.path().join("a"));
    let b = KeyStore::new(&tmp.path().join("b"));
    let pa = a.init_device().unwrap();
    let pb = b.init_device().unwrap();
    (tmp, a, b, pa, pb)
}

fn open(bytes: &[u8]) -> amagi_crypto::VerifiedTrustBundle {
    amagi_crypto::open_trust_bundle(bytes).unwrap()
}

#[test]
fn d20_import_requires_fingerprint_for_unknown_signer_and_keeps_local_revocations() {
    let (_tmp, a, b, pa, pb) = two_stores();
    let c = DeviceSecret::generate().public();
    a.add_device(&pb, &pb.fingerprint()).unwrap();
    a.add_device(&c, &c.fingerprint()).unwrap();
    let bundle = open(&a.sign_trust_bundle(None, vec![], 1).unwrap());
    // B 尚未信任 A：沒有指紋或指紋錯誤 → 拒絕
    assert!(matches!(
        b.plan_trust_import(&bundle, None),
        Err(KeyStoreError::FingerprintRequired)
    ));
    assert!(matches!(
        b.plan_trust_import(&bundle, Some(&pb.fingerprint())),
        Err(KeyStoreError::FingerprintMismatch)
    ));
    // 正確指紋 → 取得整份清單（不寫入，直到 apply）
    let before = b.load_trust().unwrap();
    let t = b
        .plan_trust_import(&bundle, Some(&pa.fingerprint().to_lowercase()))
        .unwrap();
    assert_eq!(b.load_trust().unwrap(), before);
    assert_eq!(t.devices.len(), 3);
    b.apply_trust(&t).unwrap();
    assert_eq!(b.load_trust().unwrap(), t);
    // B 撤銷 C 後，再匯入 A 的舊清單（仍列 C 為裝置）：C 維持撤銷，A 已可信因此不需指紋
    b.revoke_device(&c.device_id).unwrap();
    let t = b.plan_trust_import(&bundle, None).unwrap();
    assert!(!t.devices.iter().any(|d| d.device_id == c.device_id));
    assert!(t.revoked.iter().any(|d| d.device_id == c.device_id));
    // 已可信者提供錯誤指紋仍拒絕
    assert!(matches!(
        b.plan_trust_import(&bundle, Some(&c.fingerprint())),
        Err(KeyStoreError::FingerprintMismatch)
    ));
}

#[test]
fn d20_import_refuses_revoked_signer_self_missing_self_revoked_and_key_mismatch() {
    let (_tmp, a, b, pa, pb) = two_stores();
    // 本機不在清單 devices 內
    let bundle = open(&a.sign_trust_bundle(None, vec![], 1).unwrap());
    assert!(matches!(
        b.plan_trust_import(&bundle, Some(&pa.fingerprint())),
        Err(KeyStoreError::NotInBundle)
    ));
    // 清單把本機列為撤銷
    a.add_device(&pb, &pb.fingerprint()).unwrap();
    a.revoke_device(&pb.device_id).unwrap();
    let bundle = open(&a.sign_trust_bundle(None, vec![], 1).unwrap());
    assert!(matches!(
        b.plan_trust_import(&bundle, Some(&pa.fingerprint())),
        Err(KeyStoreError::SelfRevokedInBundle)
    ));
    // 簽署者已被本機撤銷
    let (_tmp2, a2, b2, pa2, pb2) = two_stores();
    a2.add_device(&pb2, &pb2.fingerprint()).unwrap();
    b2.add_device(&pa2, &pa2.fingerprint()).unwrap();
    b2.revoke_device(&pa2.device_id).unwrap();
    let bundle = open(&a2.sign_trust_bundle(None, vec![], 1).unwrap());
    assert!(matches!(
        b2.plan_trust_import(&bundle, Some(&pa2.fingerprint())),
        Err(KeyStoreError::SignerRevoked)
    ));
    // 同一 device_id 公鑰不同（本機記錄的 C 與清單中的 C 不同）
    let (_tmp3, a3, b3, pa3, pb3) = two_stores();
    a3.add_device(&pb3, &pb3.fingerprint()).unwrap();
    let c = DeviceSecret::generate().public();
    let mut c_forged = DeviceSecret::generate().public();
    c_forged.device_id = c.device_id.clone();
    a3.add_device(&c_forged, &c_forged.fingerprint()).unwrap();
    b3.add_device(&c, &c.fingerprint()).unwrap();
    let bundle = open(&a3.sign_trust_bundle(None, vec![], 1).unwrap());
    assert!(matches!(
        b3.plan_trust_import(&bundle, Some(&pa3.fingerprint())),
        Err(KeyStoreError::KeyMismatch(_))
    ));
}

// ───────────── D21：以既有祕密初始化、邀請紀錄 ─────────────

#[test]
fn d21_init_from_secret_uses_the_given_key_and_never_overwrites() {
    let tmp = tempfile::tempdir().unwrap();
    let ks = KeyStore::new(tmp.path());
    let given = DeviceSecret::generate();
    let public = ks.init_device_from_secret(&given).unwrap();
    assert_eq!(public, given.public());
    assert_eq!(
        ks.load_device().unwrap().to_secret_string().as_str(),
        given.to_secret_string().as_str()
    );
    assert_eq!(ks.load_trust().unwrap().devices, vec![public.clone()]);
    // 已初始化：不論同一把或另一把都不覆蓋
    for again in [&given, &DeviceSecret::generate()] {
        assert!(matches!(
            ks.init_device_from_secret(again),
            Err(KeyStoreError::AlreadyInitialized)
        ));
    }
    assert!(matches!(
        ks.init_device(),
        Err(KeyStoreError::AlreadyInitialized)
    ));
    assert_eq!(ks.load_device().unwrap().public(), public);
}

#[test]
fn d21_invite_begin_is_resumable_until_confirmed() {
    let tmp = tempfile::tempdir().unwrap();
    let ks = KeyStore::new(tmp.path());
    // 尚未初始化不可邀請
    assert!(matches!(
        ks.invite_begin(100, 200),
        Err(KeyStoreError::NotInitialized)
    ));
    let me = ks.init_device().unwrap();
    assert!(ks.invites().unwrap().is_empty());

    let first = ks.invite_begin(100, 200).unwrap();
    assert_eq!(first.record.invite_id, first.code.invite_id());
    assert_eq!(first.record.device, first.device.public());
    assert_eq!(
        (first.record.created_at, first.record.expires_at),
        (100, 200)
    );
    assert!(!first.record.published);
    // 新裝置已在可信清單；不是復原金鑰、也沒有被撤銷
    let t = ks.load_trust().unwrap();
    assert_eq!(t.devices, vec![me.clone(), first.record.device.clone()]);
    assert!(t.recovery.is_empty() && t.revoked.is_empty());

    // 未確認前再開始一次：同一把金鑰、同一組邀請碼、原本的時間，可信清單不重複加入
    let again = ks.invite_begin(150, 999).unwrap();
    assert_eq!(again.record, first.record);
    assert_eq!(
        again.device.to_secret_string().as_str(),
        first.device.to_secret_string().as_str()
    );
    assert_eq!(again.code.display().as_str(), first.code.display().as_str());
    assert_eq!(ks.load_trust().unwrap().devices.len(), 2);
    assert_eq!(ks.invites().unwrap(), vec![first.record.clone()]);

    // 確認發布：祕密與邀請碼清除，紀錄保留；重複確認視為成功
    ks.invite_confirm(&first.record.invite_id).unwrap();
    ks.invite_confirm(&first.record.invite_id).unwrap();
    let listed = ks.invites().unwrap();
    assert_eq!(listed.len(), 1);
    assert!(listed[0].published);
    assert!(matches!(
        ks.invite_confirm("0".repeat(32).as_str()),
        Err(KeyStoreError::UnknownInvite)
    ));

    // 確認後再邀請：是另一筆全新的邀請
    let second = ks.invite_begin(300, 400).unwrap();
    assert_ne!(second.record.invite_id, first.record.invite_id);
    assert_ne!(second.record.device, first.record.device);
    assert_eq!(ks.invites().unwrap().len(), 2);
    assert_eq!(ks.load_trust().unwrap().devices.len(), 3);

    // 移除紀錄只動紀錄，不動可信清單
    assert!(ks.invite_remove(&first.record.invite_id).unwrap());
    assert!(!ks.invite_remove(&first.record.invite_id).unwrap());
    assert_eq!(ks.invites().unwrap(), vec![second.record.clone()]);
    assert_eq!(ks.load_trust().unwrap().devices.len(), 3);
}

#[test]
fn d21_invite_file_is_protected_and_cleared_after_confirm() {
    let tmp = tempfile::tempdir().unwrap();
    let ks = KeyStore::new(tmp.path());
    ks.init_device().unwrap();
    let p = ks.invite_begin(100, 200).unwrap();
    let path = tmp.path().join("invites.dpapi");
    let secret = p.device.to_secret_string();
    let code = p.code.display();
    let bytes = std::fs::read(&path).unwrap();
    let text = String::from_utf8_lossy(&bytes);
    for needle in [
        "AMAGI-DEVICE-SECRET",
        "AGE-SECRET-KEY",
        code.as_str(),
        p.record.invite_id.as_str(),
        p.record.device.device_id.as_str(),
    ] {
        assert!(!text.contains(needle), "invites.dpapi 含明文 {needle}");
    }
    for line in secret.lines().filter(|l| l.len() > 16) {
        assert!(!text.contains(line), "invites.dpapi 含祕密金鑰內容");
    }
    // 被改動的檔案一律拒絕，不會默默當成沒有邀請
    let mut bad = bytes.clone();
    let n = bad.len();
    bad[n - 5] ^= 1;
    std::fs::write(&path, &bad).unwrap();
    assert!(matches!(ks.invites(), Err(KeyStoreError::Unprotect(_))));
    assert!(matches!(
        ks.invite_begin(100, 200),
        Err(KeyStoreError::Unprotect(_))
    ));
    std::fs::write(&path, &bytes).unwrap();
    // 確認後檔案變小（祕密與邀請碼已移除），且沒有殘留暫存檔
    ks.invite_confirm(&p.record.invite_id).unwrap();
    assert!(std::fs::read(&path).unwrap().len() < bytes.len());
    let names: Vec<_> = std::fs::read_dir(tmp.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().to_string())
        .collect();
    assert_eq!(names.len(), 3, "{names:?}");
}

#[test]
fn d21_invite_begin_replaces_a_pending_invite_whose_device_was_revoked() {
    let tmp = tempfile::tempdir().unwrap();
    let ks = KeyStore::new(tmp.path());
    ks.init_device().unwrap();
    let first = ks.invite_begin(100, 200).unwrap();
    // 發布前使用者自行撤銷了這台尚未存在的裝置
    ks.revoke_device(&first.record.device.device_id).unwrap();
    let second = ks.invite_begin(300, 400).unwrap();
    assert_ne!(second.record.device, first.record.device);
    assert_eq!(
        (second.record.created_at, second.record.expires_at),
        (300, 400)
    );
    assert_eq!(ks.invites().unwrap(), vec![second.record.clone()]);
    let t = ks.load_trust().unwrap();
    assert!(t.devices.contains(&second.record.device));
    assert_eq!(t.revoked, vec![first.record.device.clone()]);
    // 已發布的紀錄即使裝置之後被撤銷也保留（由上層決定何時移除）
    ks.invite_confirm(&second.record.invite_id).unwrap();
    ks.revoke_device(&second.record.device.device_id).unwrap();
    let third = ks.invite_begin(500, 600).unwrap();
    assert_eq!(ks.invites().unwrap().len(), 2);
    assert!(ks
        .load_trust()
        .unwrap()
        .devices
        .contains(&third.record.device));
}
