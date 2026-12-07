//! 加密層測試：全部使用執行時產生的測試金鑰與合成資料。

use std::collections::BTreeMap;

use amagi_crypto::*;

fn sha(n: u8) -> String {
    format!("{:02x}", n).repeat(20)
}

fn oid(n: u8) -> String {
    format!("{:02x}", n).repeat(16)
}

fn digest(n: u8) -> String {
    format!("{:02x}", n).repeat(32)
}

fn uuid() -> String {
    uuid_like(rand_byte())
}

fn rand_byte() -> u8 {
    use std::sync::atomic::{AtomicU8, Ordering};
    static N: AtomicU8 = AtomicU8::new(1);
    N.fetch_add(1, Ordering::SeqCst)
}

fn uuid_like(n: u8) -> String {
    format!("{0:02x}{0:02x}{0:02x}{0:02x}-{0:02x}{0:02x}-4{0:02x}{1}-8{0:02x}{1}-{0:02x}{0:02x}{0:02x}{0:02x}{0:02x}{0:02x}", n, "0")
}

const MAIN: &str = "refs/heads/main";

fn entry(kind: ObjectKind, n: u8, prereq: Vec<String>, tip: &str, rcpt: &str) -> ObjectEntry {
    ObjectEntry {
        object_id: oid(n),
        kind,
        ciphertext_sha256: digest(n),
        ciphertext_len: 100,
        plaintext_sha256: digest(n.wrapping_add(1)),
        plaintext_len: 90,
        prerequisites: prereq,
        refs: BTreeMap::from([(MAIN.to_string(), tip.to_string())]),
        recipients: vec![rcpt.to_string()],
    }
}

fn payload(dev: &DeviceSecret, project: &str) -> ManifestPayload {
    ManifestPayload {
        schema_version: SCHEMA_VERSION,
        project_id: project.to_string(),
        generation: 1,
        previous_manifest_digest: None,
        objects: vec![entry(ObjectKind::Full, 1, vec![], &sha(1), dev.device_id())],
        target_refs: BTreeMap::from([(MAIN.to_string(), sha(1))]),
        device_id: dev.device_id().to_string(),
        operation_id: uuid(),
        created_at: 1_767_225_600,
    }
}

fn signers(devs: &[&DeviceSecret]) -> BTreeMap<String, VerifyingKey> {
    devs.iter()
        .map(|d| (d.device_id().to_string(), d.signing_key().verifying_key()))
        .collect()
}

// ───────────── 流式加解密 ─────────────

#[test]
fn stream_round_trip_reports_both_digests() {
    let a = DeviceSecret::generate();
    let plain: Vec<u8> = (0..300_000u32).map(|i| (i % 253) as u8).collect();
    let mut cipher = Vec::new();
    let enc = encrypt_stream(&plain[..], &mut cipher, &[a.identity().to_public()]).unwrap();
    assert_eq!(enc.plaintext.sha256, sha256_hex(&plain));
    assert_eq!(enc.plaintext.len, plain.len() as u64);
    assert_eq!(enc.ciphertext.sha256, sha256_hex(&cipher));
    assert_eq!(enc.ciphertext.len, cipher.len() as u64);

    let mut out = Vec::new();
    let dec = decrypt_stream(&cipher[..], &mut out, a.identity(), 1 << 20).unwrap();
    assert_eq!(out, plain);
    assert_eq!(dec, enc);
}

#[test]
fn every_recipient_can_decrypt_and_outsider_cannot() {
    let (a, b, c) = (
        DeviceSecret::generate(),
        DeviceSecret::generate(),
        DeviceSecret::generate(),
    );
    let cipher = encrypt_bytes(
        b"synthetic",
        &[a.identity().to_public(), b.identity().to_public()],
    )
    .unwrap();
    assert_eq!(
        decrypt_bytes(&cipher, a.identity(), 64).unwrap(),
        b"synthetic"
    );
    assert_eq!(
        decrypt_bytes(&cipher, b.identity(), 64).unwrap(),
        b"synthetic"
    );
    assert!(matches!(
        decrypt_bytes(&cipher, c.identity(), 64),
        Err(CryptoError::Decrypt(_))
    ));
}

#[test]
fn no_recipients_is_refused() {
    assert!(matches!(
        encrypt_bytes(b"x", &[]),
        Err(CryptoError::NoRecipients)
    ));
}

#[test]
fn tampering_and_truncation_are_detected() {
    let a = DeviceSecret::generate();
    let plain = vec![7u8; 200_000];
    let cipher = encrypt_bytes(&plain, &[a.identity().to_public()]).unwrap();
    let id = a.identity();

    let mut flipped_body = cipher.clone();
    let n = flipped_body.len();
    flipped_body[n - 100] ^= 1;
    assert!(decrypt_bytes(&flipped_body, id, 1 << 20).is_err());

    let mut flipped_header = cipher.clone();
    flipped_header[40] ^= 1;
    assert!(decrypt_bytes(&flipped_header, id, 1 << 20).is_err());

    assert!(decrypt_bytes(&cipher[..cipher.len() / 2], id, 1 << 20).is_err());
    assert!(decrypt_bytes(&cipher[..cipher.len() - 1], id, 1 << 20).is_err());

    let mut extra = cipher.clone();
    extra.extend_from_slice(b"trailing");
    assert!(decrypt_bytes(&extra, id, 1 << 20).is_err());
}

#[test]
fn plaintext_limit_is_enforced() {
    let a = DeviceSecret::generate();
    let plain = vec![1u8; 10_000];
    let cipher = encrypt_bytes(&plain, &[a.identity().to_public()]).unwrap();
    assert!(decrypt_bytes(&cipher, a.identity(), 10_000).is_ok());
    let mut out = Vec::new();
    let r = decrypt_stream(&cipher[..], &mut out, a.identity(), 9_999);
    assert!(matches!(r, Err(CryptoError::TooLarge { limit: 9_999 })));
    assert!(out.len() <= 10_000);
}

// ───────────── 裝置金鑰 ─────────────

#[test]
fn device_secret_round_trip_and_public_parse() {
    let a = DeviceSecret::generate();
    let s = a.to_secret_string();
    let b = DeviceSecret::from_secret_string(&s).unwrap();
    assert_eq!(a.public(), b.public());
    assert_eq!(a.signing_key().to_bytes(), b.signing_key().to_bytes());
    let cipher = encrypt_bytes(b"k", &[a.identity().to_public()]).unwrap();
    assert_eq!(decrypt_bytes(&cipher, b.identity(), 8).unwrap(), b"k");

    let (r, vk) = a.public().parse_keys().unwrap();
    assert_eq!(r.to_string(), a.public().age_recipient);
    assert_eq!(vk, a.signing_key().verifying_key());
}

#[test]
fn malformed_secrets_and_publics_are_rejected() {
    let a = DeviceSecret::generate();
    let s = a.to_secret_string();
    for bad in [
        String::new(),
        s.replacen("AMAGI-DEVICE-SECRET-1", "AMAGI-DEVICE-SECRET-2", 1),
        s.lines().take(3).collect::<Vec<_>>().join("\n"),
        format!("{}extra\n", s.as_str()),
        s.replacen(a.device_id(), "not-a-uuid", 1),
    ] {
        assert!(DeviceSecret::from_secret_string(&bad).is_err(), "{bad:?}");
    }
    let mut p = a.public();
    p.verify_key = "00".repeat(31);
    assert!(p.parse_keys().is_err());
    let mut p = a.public();
    p.age_recipient = "age1notakey".into();
    assert!(p.parse_keys().is_err());
    let mut p = a.public();
    p.device_id = p.device_id.to_uppercase();
    assert!(p.parse_keys().is_err());
}

#[test]
fn fingerprint_is_stable_and_covers_every_field() {
    let a = DeviceSecret::generate();
    let p = a.public();
    let fp = p.fingerprint();
    assert_eq!(fp, p.clone().fingerprint());
    assert_eq!(fp.len(), 8 * 4 + 7);
    assert!(fp.split('-').all(|g| g.len() == 4
        && g.bytes()
            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_lowercase())));
    let other = DeviceSecret::generate().public();
    let mut x = p.clone();
    x.device_id = other.device_id.clone();
    assert_ne!(x.fingerprint(), fp);
    let mut x = p.clone();
    x.age_recipient = other.age_recipient.clone();
    assert_ne!(x.fingerprint(), fp);
    let mut x = p.clone();
    x.verify_key = other.verify_key.clone();
    assert_ne!(x.fingerprint(), fp);
}

// ───────────── manifest ─────────────

#[test]
fn seal_and_open_round_trip() {
    let a = DeviceSecret::generate();
    let p = payload(&a, &uuid());
    let (env, d) = seal(&p, a.device_id(), a.signing_key()).unwrap();
    let v = open(&env, &signers(&[&a])).unwrap();
    assert_eq!(v.payload(), &p);
    assert_eq!(v.digest(), d);
}

#[test]
fn signature_and_signer_checks() {
    let (a, evil) = (DeviceSecret::generate(), DeviceSecret::generate());
    let p = payload(&a, &uuid());
    let (env, _) = seal(&p, a.device_id(), a.signing_key()).unwrap();

    // 未受信任的簽章者
    assert!(matches!(
        open(&env, &signers(&[&evil])),
        Err(CryptoError::UntrustedSigner(_))
    ));

    // 改 payload、保留原簽章
    let mut j: serde_json::Value = serde_json::from_slice(&env).unwrap();
    let pj = j["payload_json"]
        .as_str()
        .unwrap()
        .replace("\"generation\":1", "\"generation\":2");
    j["payload_json"] = pj.into();
    let tampered = serde_json::to_vec(&j).unwrap();
    assert!(matches!(
        open(&tampered, &signers(&[&a])),
        Err(CryptoError::BadSignature)
    ));

    // 冒用 A 的 device_id、以攻擊者金鑰簽章
    let forged = seal(&p, a.device_id(), evil.signing_key()).unwrap().0;
    assert!(matches!(
        open(&forged, &signers(&[&a, &evil])),
        Err(CryptoError::BadSignature)
    ));

    // 攻擊者以自己的身份簽，但 payload 宣稱是 A 發布
    let mut j: serde_json::Value = serde_json::from_slice(&forged).unwrap();
    j["signer_device_id"] = evil.device_id().into();
    let sig = {
        use ed25519_dalek::Signer;
        let pj = j["payload_json"].as_str().unwrap();
        let mut m = b"amagi-sync/manifest/v1\n".to_vec();
        m.extend_from_slice(pj.as_bytes());
        hex::encode(evil.signing_key().sign(&m).to_bytes())
    };
    j["signature"] = sig.into();
    let mismatch = serde_json::to_vec(&j).unwrap();
    assert!(matches!(
        open(&mismatch, &signers(&[&a, &evil])),
        Err(CryptoError::BadManifest(_))
    ));

    // seal 也拒絕替別人簽
    assert!(seal(&p, evil.device_id(), evil.signing_key()).is_err());
}

#[test]
fn unknown_fields_and_garbage_are_rejected() {
    let a = DeviceSecret::generate();
    let p = payload(&a, &uuid());
    let (env, _) = seal(&p, a.device_id(), a.signing_key()).unwrap();
    let mut j: serde_json::Value = serde_json::from_slice(&env).unwrap();
    j["extra"] = 1.into();
    assert!(open(&serde_json::to_vec(&j).unwrap(), &signers(&[&a])).is_err());
    assert!(open(b"not json", &signers(&[&a])).is_err());
    assert!(open(
        &vec![b' '; (MAX_MANIFEST_BYTES + 1) as usize],
        &signers(&[&a])
    )
    .is_err());
}

#[test]
fn structural_validation_table() {
    let a = DeviceSecret::generate();
    let me = a.device_id().to_string();
    let base = payload(&a, &uuid());
    assert!(base.validate().is_ok());

    let inc =
        |n: u8, pre: u8, tip: u8| entry(ObjectKind::Incremental, n, vec![sha(pre)], &sha(tip), &me);
    let mut good2 = base.clone();
    good2.generation = 2;
    good2.previous_manifest_digest = Some(digest(9));
    good2.objects.push(inc(2, 1, 2));
    good2.target_refs.insert(MAIN.into(), sha(2));
    assert!(good2.validate().is_ok());

    type Mut = Box<dyn Fn(&mut ManifestPayload)>;
    let cases: Vec<(&str, Mut)> = vec![
        ("schema", Box::new(|p| p.schema_version = 2)),
        ("project_id", Box::new(|p| p.project_id = "../x".into())),
        ("operation_id", Box::new(|p| p.operation_id = "op".into())),
        ("gen0", Box::new(|p| p.generation = 0)),
        (
            "gen1 有前代",
            Box::new(|p| p.previous_manifest_digest = Some(digest(1))),
        ),
        ("gen2 無前代", Box::new(|p| p.generation = 2)),
        (
            "前代 digest 格式",
            Box::new(|p| {
                p.generation = 2;
                p.previous_manifest_digest = Some("XYZ".into());
            }),
        ),
        ("objects 空", Box::new(|p| p.objects.clear())),
        (
            "首物件非 checkpoint",
            Box::new(|p| p.objects[0].kind = ObjectKind::Incremental),
        ),
        (
            "checkpoint 有前置",
            Box::new(|p| p.objects[0].prerequisites = vec![sha(5)]),
        ),
        (
            "object_id 格式",
            Box::new(|p| p.objects[0].object_id = "../../etc".into()),
        ),
        (
            "ref 越界",
            Box::new(|p| {
                p.objects[0].refs = BTreeMap::from([("refs/heads/../config".into(), sha(1))]);
                p.target_refs = p.objects[0].refs.clone();
            }),
        ),
        (
            "ref 非 heads",
            Box::new(|p| {
                p.objects[0].refs = BTreeMap::from([("refs/tags/v1".into(), sha(1))]);
                p.target_refs = p.objects[0].refs.clone();
            }),
        ),
        (
            "SHA 大寫",
            Box::new(|p| {
                // 先讓物件鏈與 target 一致指向含字母的 SHA，再只把 target 改成大寫
                p.objects[0].refs.insert(MAIN.into(), sha(0xab));
                p.target_refs.insert(MAIN.into(), sha(0xab).to_uppercase());
            }),
        ),
        (
            "物件 SHA 大寫",
            Box::new(|p| {
                p.objects[0]
                    .refs
                    .insert(MAIN.into(), sha(0xab).to_uppercase());
                p.target_refs = p.objects[0].refs.clone();
            }),
        ),
        (
            "target 不一致",
            Box::new(|p| {
                p.target_refs.insert(MAIN.into(), sha(3));
            }),
        ),
        (
            "ref 為 HEAD",
            Box::new(|p| {
                p.objects[0].refs = BTreeMap::from([("refs/heads/HEAD".into(), sha(1))]);
                p.target_refs = p.objects[0].refs.clone();
            }),
        ),
        (
            "ref 短名以 refs/ 開頭",
            Box::new(|p| {
                p.objects[0].refs = BTreeMap::from([("refs/heads/refs/x".into(), sha(1))]);
                p.target_refs = p.objects[0].refs.clone();
            }),
        ),
        (
            "recipients 空",
            Box::new(|p| p.objects[0].recipients.clear()),
        ),
        ("長度 0", Box::new(|p| p.objects[0].plaintext_len = 0)),
    ];
    for (name, f) in cases {
        let mut p = base.clone();
        f(&mut p);
        assert!(p.validate().is_err(), "應拒絕：{name}");
    }

    let cases2: Vec<(&str, Mut)> = vec![
        (
            "增量無前置",
            Box::new(|p| p.objects[1].prerequisites.clear()),
        ),
        (
            "第二個 checkpoint",
            Box::new(|p| {
                p.objects[1].kind = ObjectKind::Full;
                p.objects[1].prerequisites.clear();
            }),
        ),
        (
            "object_id 重複",
            Box::new(|p| p.objects[1].object_id = p.objects[0].object_id.clone()),
        ),
        (
            "target 指向中間版本",
            Box::new(|p| {
                p.target_refs.insert(MAIN.into(), sha(1));
            }),
        ),
    ];
    for (name, f) in cases2 {
        let mut p = good2.clone();
        f(&mut p);
        assert!(p.validate().is_err(), "應拒絕：{name}");
    }
}

#[test]
fn successor_chain_checks() {
    let a = DeviceSecret::generate();
    let me = a.device_id().to_string();
    let project = uuid();
    let p1 = payload(&a, &project);
    let (e1, _) = seal(&p1, &me, a.signing_key()).unwrap();
    let v1 = open(&e1, &signers(&[&a])).unwrap();

    let mut p2 = p1.clone();
    p2.generation = 2;
    p2.previous_manifest_digest = Some(v1.digest().to_string());
    p2.objects.push(entry(
        ObjectKind::Incremental,
        2,
        vec![sha(1)],
        &sha(2),
        &me,
    ));
    p2.target_refs.insert(MAIN.into(), sha(2));
    p2.operation_id = uuid();
    let v2 = open(&seal(&p2, &me, a.signing_key()).unwrap().0, &signers(&[&a])).unwrap();
    assert!(check_successor(&v1, &v2).is_ok());

    // 前代 digest 指向別的版本（分叉）
    let mut fork = p2.clone();
    fork.previous_manifest_digest = Some(digest(7));
    let vf = open(
        &seal(&fork, &me, a.signing_key()).unwrap().0,
        &signers(&[&a]),
    )
    .unwrap();
    assert!(matches!(
        check_successor(&v1, &vf),
        Err(CryptoError::BrokenChain(_))
    ));

    // 跳代
    let mut skip = p2.clone();
    skip.generation = 3;
    let vs = open(
        &seal(&skip, &me, a.signing_key()).unwrap().0,
        &signers(&[&a]),
    )
    .unwrap();
    assert!(check_successor(&v1, &vs).is_err());

    // 不同專案
    let mut other = p2.clone();
    other.project_id = uuid();
    let vo = open(
        &seal(&other, &me, a.signing_key()).unwrap().0,
        &signers(&[&a]),
    )
    .unwrap();
    assert!(check_successor(&v1, &vo).is_err());

    // 倒序
    assert!(check_successor(&v2, &v1).is_err());
}

// ───────────── G07：tag 命名空間、鏈內與跨代不可變 ─────────────

const TAG: &str = "refs/tags/v1.0";

#[test]
fn g07_tag_refs_namespaces_and_immutability() {
    let a = DeviceSecret::generate();
    let me = a.device_id().to_string();
    let base = payload(&a, &uuid());

    // 接受 refs/tags/*（同時有分支）
    let mut with_tag = base.clone();
    with_tag.objects[0].refs.insert(TAG.into(), sha(1));
    with_tag.target_refs.insert(TAG.into(), sha(1));
    assert!(with_tag.validate().is_ok());
    // seal／open 往返亦可
    let (env, _) = seal(&with_tag, &me, a.signing_key()).unwrap();
    assert!(open(&env, &signers(&[&a])).is_ok());

    // 其他命名空間或不安全名稱一律拒絕
    for r in [
        "refs/notes/commits",
        "refs/remotes/origin/main",
        "refs/amagi/tags/v1",
        "refs/heads2/x",
        "refs/tags/",
        "refs/tags/../x",
        "refs/tags/HEAD",
        "refs/tags/refs/heads/x",
        "refs/tags/a b",
        "refs/tags/-x",
        "refs/tags/x.lock",
        "tags/v1",
    ] {
        let mut p = base.clone();
        p.objects[0].refs.insert(r.into(), sha(1));
        p.target_refs.insert(r.into(), sha(1));
        assert!(p.validate().is_err(), "應拒絕 {r}");
    }

    // 只有 tag、沒有任何分支：拒絕
    let mut tag_only = base.clone();
    tag_only.objects[0].refs = BTreeMap::from([(TAG.into(), sha(1))]);
    tag_only.target_refs = tag_only.objects[0].refs.clone();
    assert!(tag_only.validate().is_err(), "manifest 至少要有一個分支");

    // 同一物件鏈：分支前進可，tag 改值拒絕，tag 同值重複宣告可
    let mut chain = with_tag.clone();
    chain.generation = 2;
    chain.previous_manifest_digest = Some(digest(9));
    chain.objects.push(entry(
        ObjectKind::Incremental,
        2,
        vec![sha(1)],
        &sha(2),
        &me,
    ));
    chain.target_refs.insert(MAIN.into(), sha(2));
    assert!(chain.validate().is_ok());
    let mut moved = chain.clone();
    moved.objects[1].refs.insert(TAG.into(), sha(2));
    moved.target_refs.insert(TAG.into(), sha(2));
    assert!(moved.validate().is_err(), "鏈內 tag 改值應拒絕");
    let mut same = chain.clone();
    same.objects[1].refs.insert(TAG.into(), sha(1));
    assert!(same.validate().is_ok(), "鏈內 tag 同值重複宣告應接受");

    // 跨代（含 checkpoint 重置物件鏈）：已發布 ref 不得消失、tag 不得改指向
    assert!(check_refs_follow(&with_tag, &chain).is_ok());
    let mut new_ref = chain.clone();
    new_ref.target_refs.insert("refs/heads/dev".into(), sha(5));
    assert!(check_refs_follow(&with_tag, &new_ref).is_ok());
    let mut dropped_tag = chain.clone();
    dropped_tag.target_refs.remove(TAG);
    assert!(check_refs_follow(&with_tag, &dropped_tag).is_err());
    let mut dropped_branch = new_ref.clone();
    dropped_branch.target_refs.remove("refs/heads/dev");
    assert!(check_refs_follow(&new_ref, &dropped_branch).is_err());
    let mut tag_moved = chain.clone();
    tag_moved.target_refs.insert(TAG.into(), sha(3));
    assert!(matches!(
        check_refs_follow(&with_tag, &tag_moved),
        Err(CryptoError::BrokenChain(_))
    ));
}

// ───────────── D20：信任清單檔 ─────────────

fn bundle_payload(signer: &DeviceSecret, others: &[&DeviceSecret]) -> TrustBundlePayload {
    let mut devices = vec![signer.public()];
    devices.extend(others.iter().map(|d| d.public()));
    TrustBundlePayload {
        format_version: TRUST_BUNDLE_VERSION,
        signer: signer.public(),
        created_at: 1,
        devices,
        recovery: vec![],
        revoked: vec![],
        storage_url: Some("https://example.invalid/vault.git".into()),
        projects: vec![ProjectAnchor {
            project_id: uuid(),
            branches: vec!["main".into()],
            tags: vec!["v1".into()],
            generation: 3,
            manifest_digest: digest(3),
            storage_head: sha(3),
        }],
    }
}

#[test]
fn d20_trust_bundle_roundtrip_and_contains_no_secret() {
    let a = DeviceSecret::generate();
    let b = DeviceSecret::generate();
    let p = bundle_payload(&a, &[&b]);
    let bytes = seal_trust_bundle(&p, &a).unwrap();
    let v = open_trust_bundle(&bytes).unwrap();
    assert_eq!(v.payload(), &p);
    assert_eq!(v.digest().len(), 64);
    // 不含任何祕密（裝置祕密金鑰的各行、age 祕密、Ed25519 祕密的十六進位）
    let text = String::from_utf8_lossy(&bytes);
    for d in [&a, &b] {
        let secret = d.to_secret_string();
        assert!(!text.contains("AGE-SECRET-KEY") && !text.contains("AMAGI-DEVICE-SECRET"));
        // device_id 那一行是公開資訊，其餘（age 祕密、Ed25519 祕密）不得出現
        for line in secret
            .lines()
            .filter(|l| l.len() > 16 && *l != d.device_id())
        {
            assert!(!text.contains(line), "信任清單檔含祕密金鑰內容");
        }
        assert!(!text.contains(&hex::encode(d.signing_key().to_bytes())));
    }
}

#[test]
fn d20_trust_bundle_tamper_and_format_are_refused() {
    let a = DeviceSecret::generate();
    let b = DeviceSecret::generate();
    let bytes = seal_trust_bundle(&bundle_payload(&a, &[&b]), &a).unwrap();
    // 簽章改一個位元
    let mut env: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    let sig = env["signature"].as_str().unwrap().to_string();
    let flipped = format!("{}{}", if &sig[..1] == "0" { "1" } else { "0" }, &sig[1..]);
    env["signature"] = flipped.into();
    assert!(matches!(
        open_trust_bundle(&serde_json::to_vec(&env).unwrap()),
        Err(CryptoError::BadSignature)
    ));
    // 內容被改（多加一台裝置）
    let mut env: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    let mut payload: serde_json::Value =
        serde_json::from_str(env["payload_json"].as_str().unwrap()).unwrap();
    payload["devices"]
        .as_array_mut()
        .unwrap()
        .push(serde_json::to_value(DeviceSecret::generate().public()).unwrap());
    env["payload_json"] = payload.to_string().into();
    assert!(matches!(
        open_trust_bundle(&serde_json::to_vec(&env).unwrap()),
        Err(CryptoError::BadSignature)
    ));
    // 信封換成另一把金鑰（簽署者與 payload 不符）
    let c = DeviceSecret::generate();
    let mut env: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    env["signer"] = serde_json::to_value(c.public()).unwrap();
    assert!(open_trust_bundle(&serde_json::to_vec(&env).unwrap()).is_err());
    // 未知欄位、簽署者不在 devices、重複裝置、格式版本 → 拒絕
    let mut env: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    env["extra"] = 1.into();
    assert!(open_trust_bundle(&serde_json::to_vec(&env).unwrap()).is_err());
    let mut p = bundle_payload(&a, &[&b]);
    p.devices.retain(|d| d.device_id != a.device_id());
    assert!(seal_trust_bundle(&p, &a).is_err());
    let mut p = bundle_payload(&a, &[&b]);
    p.revoked.push(b.public());
    assert!(seal_trust_bundle(&p, &a).is_err());
    let mut p = bundle_payload(&a, &[]);
    p.format_version = 2;
    assert!(seal_trust_bundle(&p, &a).is_err());
    // payload.signer 與簽署金鑰不符
    let p = bundle_payload(&a, &[]);
    assert!(seal_trust_bundle(&p, &b).is_err());
}
