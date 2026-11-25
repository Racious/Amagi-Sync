//! 同步核心 POC：storage 以「bare 鏡像 + plumbing」操作，專案 repo 只寫入隔離 ref。
//! 絕不使用 reset --hard、clean、force push、stash；失敗的發布只留下無人引用的本機物件。

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use ed25519_dalek::{SigningKey, VerifyingKey};
use rand::RngCore;

use crate::crypto::{self, age_decrypt, age_encrypt, sha256_hex, ManifestPayload, ObjectEntry};
use crate::gitx::{p2s, Ctx, Res};

pub const STORAGE_BRANCH: &str = "refs/heads/main";
pub const STORAGE_TRACK: &str = "refs/remotes/origin/main";
/// 外層 commit 訊息固定為通用文字，不含專案名、branch、SHA。
pub const STORAGE_MSG: &str = "amagi-sync: publish";
/// 錯誤訊息標記：曾信任的共享狀態（manifest 或 storage 分支）現在缺失。
pub const TRUSTED_STATE_MISSING: &str = "trusted state missing";

#[derive(Clone)]
pub struct Trust {
    pub recipients: Vec<age::x25519::Recipient>,
    pub signers: BTreeMap<String, VerifyingKey>,
}

pub struct Device {
    pub name: String,
    pub device_id: String,
    pub identity: age::x25519::Identity,
    pub signing: SigningKey,
    pub storage_url: String,
    /// storage 的本機 bare 鏡像（無工作目錄，明文不可能落在其中）
    pub mirror: PathBuf,
    /// 明文暫存目錄（POC：位於隔離 run 目錄內）
    pub tmp: PathBuf,
    pub trust: Trust,
    /// 專案 → 最後可信 (generation, manifest digest)
    pub last_trusted: BTreeMap<String, (u64, String)>,
}

pub struct Project {
    pub id: String,
    pub branch: String,
}

impl Project {
    pub fn branch_ref(&self) -> String {
        format!("refs/heads/{}", self.branch)
    }
    pub fn amagi_ref(&self) -> String {
        format!("refs/remotes/amagi/{}", self.branch)
    }
    pub fn manifest_path(&self) -> String {
        format!("projects/{}/manifest.age", self.id)
    }
    pub fn object_path(&self, oid: &str) -> String {
        format!("projects/{}/objects/{}.age", self.id, oid)
    }
}

pub fn rand_hex(n: usize) -> String {
    let mut b = vec![0u8; n];
    rand::rngs::OsRng.fill_bytes(&mut b);
    hex::encode(b)
}

pub fn is_hex(s: &str, len: usize) -> bool {
    s.len() == len
        && s.bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
}

/// storage 內允許出現的路徑（allowlist）。
pub fn allowed_storage_path(p: &str) -> bool {
    let parts: Vec<&str> = p.split('/').collect();
    let uuid_ok = |u: &str| u.len() == 36 && u.bytes().all(|c| c.is_ascii_hexdigit() || c == b'-');
    match parts.as_slice() {
        ["projects", u, "manifest.age"] => uuid_ok(u),
        ["projects", u, "objects", f] => {
            uuid_ok(u)
                && f.strip_suffix(".age")
                    .map(|o| is_hex(o, 32))
                    .unwrap_or(false)
        }
        _ => false,
    }
}

impl Device {
    pub fn new(ctx: &Ctx, name: &str, storage_url: &str) -> Res<Device> {
        let identity = age::x25519::Identity::generate();
        let signing = SigningKey::generate(&mut rand::rngs::OsRng);
        let trust = Trust {
            recipients: vec![],
            signers: BTreeMap::new(),
        };
        Self::assemble(
            ctx,
            name,
            name,
            identity,
            signing,
            storage_url,
            trust,
            BTreeMap::new(),
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn assemble(
        ctx: &Ctx,
        name: &str,
        dir_tag: &str,
        identity: age::x25519::Identity,
        signing: SigningKey,
        storage_url: &str,
        trust: Trust,
        last_trusted: BTreeMap<String, (u64, String)>,
    ) -> Res<Device> {
        let mirror = ctx.root.join(format!("mirror-{dir_tag}.git"));
        let tmp = ctx.root.join(format!("tmp-{dir_tag}"));
        std::fs::create_dir_all(&tmp).map_err(|e| e.to_string())?;
        ctx.git_ok(
            &ctx.root,
            name,
            &["init", "--bare", "-q", "-b", "main", p2s(&mirror)],
        )?;
        Ok(Device {
            name: name.to_string(),
            device_id: format!("dev-{}", name.to_lowercase()),
            identity,
            signing,
            storage_url: storage_url.to_string(),
            mirror,
            tmp,
            trust,
            last_trusted,
        })
    }

    /// 同一裝置身份、另開一份 storage 鏡像（用於指向被竄改的 storage 或全新還原）。
    pub fn fork_with_mirror(
        &self,
        ctx: &Ctx,
        tag: &str,
        storage_url: &str,
        keep_trust_state: bool,
    ) -> Res<Device> {
        let mut d = Self::assemble(
            ctx,
            &self.name,
            &format!("{}-{tag}", self.name),
            self.identity.clone(),
            self.signing.clone(),
            storage_url,
            self.trust.clone(),
            if keep_trust_state {
                self.last_trusted.clone()
            } else {
                BTreeMap::new()
            },
        )?;
        d.device_id = self.device_id.clone();
        Ok(d)
    }
}

// ───────────────────────── git 小工具 ─────────────────────────

pub fn rev_parse_opt(ctx: &Ctx, repo: &Path, who: &str, rev: &str) -> Option<String> {
    let o = ctx.git(repo, who, &["rev-parse", "--verify", "-q", rev]);
    if o.ok() {
        Some(o.text())
    } else {
        None
    }
}

pub fn commit_exists(ctx: &Ctx, repo: &Path, who: &str, sha: &str) -> bool {
    ctx.git(repo, who, &["cat-file", "-e", &format!("{sha}^{{commit}}")])
        .ok()
}

pub fn is_ancestor(ctx: &Ctx, repo: &Path, who: &str, a: &str, b: &str) -> Res<bool> {
    let o = ctx.git(repo, who, &["merge-base", "--is-ancestor", a, b]);
    match o.code {
        0 => Ok(true),
        1 => Ok(false),
        _ => Err(format!(
            "merge-base --is-ancestor 失敗: {}",
            o.stderr.trim()
        )),
    }
}

fn cat_blob(ctx: &Ctx, repo: &Path, who: &str, commit: &str, path: &str) -> Res<Vec<u8>> {
    let o = ctx.git(
        repo,
        who,
        &["cat-file", "blob", &format!("{commit}:{path}")],
    );
    if o.ok() {
        Ok(o.stdout)
    } else {
        Err(format!("storage 物件缺失: {path}"))
    }
}

pub fn read_storage_blob(ctx: &Ctx, dev: &Device, commit: &str, path: &str) -> Res<Vec<u8>> {
    cat_blob(ctx, &dev.mirror, &dev.name, commit, path)
}

/// 以暫時 index + plumbing 在 bare repo 內建立「parent + 指定檔案」的 commit，不移動任何 ref。
pub fn build_commit(
    ctx: &Ctx,
    repo: &Path,
    who: &str,
    parent: Option<&str>,
    files: &[(String, Vec<u8>)],
    scratch: &Path,
) -> Res<String> {
    let idx = scratch.join(format!("index-{}", rand_hex(6)));
    let env = [("GIT_INDEX_FILE", p2s(&idx))];
    let run = |args: &[&str]| -> Res<String> {
        let o = ctx.git_full(repo, who, args, &env);
        if o.ok() {
            Ok(o.text())
        } else {
            Err(format!("git {:?} 失敗: {}", args, o.stderr.trim()))
        }
    };
    let result = (|| {
        match parent {
            Some(p) => run(&["read-tree", p])?,
            None => run(&["read-tree", "--empty"])?,
        };
        for (path, bytes) in files {
            let f = scratch.join(format!("blob-{}", rand_hex(6)));
            std::fs::write(&f, bytes).map_err(|e| e.to_string())?;
            let sha = run(&["hash-object", "-w", "--no-filters", "--", p2s(&f)]);
            let _ = std::fs::remove_file(&f);
            let sha = sha?;
            run(&[
                "update-index",
                "--add",
                "--cacheinfo",
                &format!("100644,{sha},{path}"),
            ])?;
        }
        let tree = run(&["write-tree"])?;
        // 上傳前 allowlist 檢查：tree 內每個路徑都必須是密文物件或 manifest
        for p in run(&["ls-tree", "-r", "--name-only", &tree])?.lines() {
            if !allowed_storage_path(p) {
                return Err(format!("storage allowlist 拒絕路徑: {p}"));
            }
        }
        match parent {
            Some(p) => run(&["commit-tree", &tree, "-p", p, "-m", STORAGE_MSG]),
            None => run(&["commit-tree", &tree, "-m", STORAGE_MSG]),
        }
    })();
    let _ = std::fs::remove_file(&idx);
    result
}

/// 解析 bundle v2 標頭：回傳 (prerequisites, [(sha, ref)], pack 物件數)。
pub fn parse_bundle(b: &[u8]) -> Res<(Vec<String>, Vec<(String, String)>, u32)> {
    let pos = b
        .windows(2)
        .position(|w| w == b"\n\n")
        .ok_or("bundle 標頭不完整")?;
    let header = std::str::from_utf8(&b[..pos]).map_err(|_| "bundle 標頭非 UTF-8")?;
    let mut lines = header.lines();
    if lines.next() != Some("# v2 git bundle") {
        return Err("非 v2 git bundle".into());
    }
    let (mut pre, mut heads) = (vec![], vec![]);
    for l in lines {
        if let Some(rest) = l.strip_prefix('-') {
            pre.push(rest.chars().take(40).collect());
        } else if let Some((sha, name)) = l.split_once(' ') {
            heads.push((sha.to_string(), name.to_string()));
        }
    }
    let pack = &b[pos + 2..];
    if pack.len() < 12 || &pack[..4] != b"PACK" {
        return Err("bundle 內找不到 pack".into());
    }
    let count = u32::from_be_bytes([pack[8], pack[9], pack[10], pack[11]]);
    Ok((pre, heads, count))
}

// ───────────────────────── storage ─────────────────────────

/// 抓取 storage 最新 head 到鏡像的追蹤 ref。刻意不加 `+`：遠端若被回滾（非 fast-forward）即失敗。
pub fn storage_fetch(ctx: &Ctx, dev: &Device) -> Res<Option<String>> {
    let ls = ctx.git_ok(
        &dev.mirror,
        &dev.name,
        &["ls-remote", &dev.storage_url, STORAGE_BRANCH],
    )?;
    if ls.is_empty() {
        return Ok(None);
    }
    let spec = format!("{STORAGE_BRANCH}:{STORAGE_TRACK}");
    let o = ctx.git(
        &dev.mirror,
        &dev.name,
        &["fetch", "--no-tags", &dev.storage_url, &spec],
    );
    if !o.ok() {
        return Err(format!(
            "storage fetch 被拒（可能為遠端回滾／分叉）: {}",
            o.stderr.trim()
        ));
    }
    Ok(Some(ctx.git_ok(
        &dev.mirror,
        &dev.name,
        &["rev-parse", STORAGE_TRACK],
    )?))
}

/// 讀取並驗證某專案的 manifest：解密 → 驗簽 → project_id／schema → 回滾與分叉檢查。
pub fn read_manifest(
    ctx: &Ctx,
    dev: &Device,
    pj: &Project,
    head: &str,
) -> Res<Option<(ManifestPayload, String)>> {
    let path = pj.manifest_path();
    let ls = ctx.git_ok(
        &dev.mirror,
        &dev.name,
        &["ls-tree", "--name-only", head, "--", &path],
    )?;
    if ls.is_empty() {
        // 「從未發布」與「曾信任、現在缺失」必須分開：後者不得被當成首次發布
        if let Some((g, _)) = dev.last_trusted.get(&pj.id) {
            return Err(format!(
                "{TRUSTED_STATE_MISSING}: 此專案曾驗證到 generation {g}，但 storage 上已無 manifest；拒絕重新初始化"
            ));
        }
        return Ok(None);
    }
    let cipher = cat_blob(ctx, &dev.mirror, &dev.name, head, &path)?;
    let plain =
        age_decrypt(&cipher, &dev.identity).map_err(|e| format!("manifest decrypt failed: {e}"))?;
    let (m, digest) = crypto::open(&plain, &dev.trust.signers)?;
    if m.schema_version != 1 {
        return Err(format!(
            "不支援的 manifest schema_version {}",
            m.schema_version
        ));
    }
    if m.project_id != pj.id {
        return Err("manifest project_id 與路徑不符".into());
    }
    if let Some((g, d)) = dev.last_trusted.get(&pj.id) {
        if m.generation < *g {
            return Err(format!(
                "manifest rollback: generation {} < 可信 {}",
                m.generation, g
            ));
        }
        if m.generation == *g && &digest != d {
            return Err("manifest fork: 相同 generation 但 digest 不同".into());
        }
    }
    Ok(Some((m, digest)))
}

pub struct Fetched {
    pub storage_head: Option<String>,
    pub manifest: Option<(ManifestPayload, String)>,
    pub published: Option<String>,
}

/// 遠端看起來「尚未發布」時呼叫：只有在本機從未信任過此專案的任何發布時才放行。
/// 判斷依據為記憶體中的可信狀態，加上專案 repo 內既有的隔離 ref（行程重啟後仍在）。
/// 兩者任一存在即回傳錯誤，呼叫端不得建立 bundle 或 push。
fn ensure_never_trusted(ctx: &Ctx, dev: &Device, repo: &Path, pj: &Project, what: &str) -> Res<()> {
    if let Some((g, _)) = dev.last_trusted.get(&pj.id) {
        return Err(format!(
            "{TRUSTED_STATE_MISSING}: {what}，但此專案曾驗證到 generation {g}；拒絕重新初始化"
        ));
    }
    if let Some(sha) = rev_parse_opt(ctx, repo, &dev.name, &pj.amagi_ref()) {
        return Err(format!(
            "{TRUSTED_STATE_MISSING}: {what}，但本機 {} 已記錄曾發布的 {}；拒絕重新初始化",
            pj.amagi_ref(),
            &sha[..sha.len().min(8)]
        ));
    }
    Ok(())
}

/// Fetch：驗證 manifest 與物件鏈，把已發布版本帶進隔離 ref `refs/remotes/amagi/<branch>`。
/// 不觸碰工作區、index、目前分支。
pub fn fetch_project(ctx: &Ctx, dev: &mut Device, repo: &Path, pj: &Project) -> Res<Fetched> {
    let none = |h| Fetched {
        storage_head: h,
        manifest: None,
        published: None,
    };
    let Some(head) = storage_fetch(ctx, dev)? else {
        ensure_never_trusted(ctx, dev, repo, pj, "storage 分支不存在")?;
        return Ok(none(None));
    };
    let Some((m, digest)) = read_manifest(ctx, dev, pj, &head)? else {
        ensure_never_trusted(ctx, dev, repo, pj, "storage 上已無此專案的 manifest")?;
        return Ok(none(Some(head)));
    };
    let who = dev.name.clone();
    let bref = pj.branch_ref();
    let aref = pj.amagi_ref();
    if m.target_refs.keys().any(|k| k != &bref) {
        return Err("manifest 含 allowlist 以外的 ref".into());
    }
    let target = m
        .target_refs
        .get(&bref)
        .ok_or("manifest 缺少目標 ref")?
        .clone();
    if !is_hex(&target, 40) {
        return Err("manifest 目標 SHA 格式錯誤".into());
    }
    let mut applied = 0;
    for obj in &m.objects {
        if !is_hex(&obj.object_id, 32) || obj.refs.keys().any(|k| k != &bref) {
            return Err("manifest 物件項目格式錯誤".into());
        }
        let t = obj.refs.get(&bref).ok_or("物件缺少 ref")?;
        if !is_hex(t, 40) || obj.prerequisites.iter().any(|p| !is_hex(p, 40)) {
            return Err("manifest 物件 SHA 格式錯誤".into());
        }
        if commit_exists(ctx, repo, &who, t) {
            continue; // 本機已有此版本，不需下載解密
        }
        for p in &obj.prerequisites {
            if !commit_exists(ctx, repo, &who, p) {
                return Err(format!("missing prerequisite {p}，停止（未改動工作區）"));
            }
        }
        let cipher = cat_blob(
            ctx,
            &dev.mirror,
            &who,
            &head,
            &pj.object_path(&obj.object_id),
        )?;
        if sha256_hex(&cipher) != obj.ciphertext_sha256 {
            return Err(format!(
                "ciphertext digest mismatch: object {}",
                obj.object_id
            ));
        }
        let plain = age_decrypt(&cipher, &dev.identity)
            .map_err(|e| format!("object decrypt failed: {e}"))?;
        if plain.len() as u64 != obj.plaintext_len || sha256_hex(&plain) != obj.plaintext_sha256 {
            return Err(format!(
                "plaintext digest mismatch: object {}",
                obj.object_id
            ));
        }
        let f = dev.tmp.join(format!("pull-{}.bundle", obj.object_id));
        std::fs::write(&f, &plain).map_err(|e| e.to_string())?;
        let r = (|| -> Res<()> {
            ctx.git_ok(repo, &who, &["bundle", "verify", p2s(&f)])?;
            // 無 `+`：隔離 ref 只能 fast-forward
            ctx.git_ok(
                repo,
                &who,
                &["fetch", "--no-tags", p2s(&f), &format!("{bref}:{aref}")],
            )?;
            Ok(())
        })();
        let _ = std::fs::remove_file(&f);
        r?;
        applied += 1;
    }
    if !commit_exists(ctx, repo, &who, &target) {
        return Err("物件鏈套用後仍缺少目標 commit".into());
    }
    let cur = rev_parse_opt(ctx, repo, &who, &aref);
    if cur.as_deref() != Some(target.as_str()) {
        if let Some(c) = &cur {
            if !is_ancestor(ctx, repo, &who, c, &target)? {
                return Err("已發布 ref 非 fast-forward（疑似回滾或分叉），拒絕更新".into());
            }
        }
        ctx.git_ok(repo, &who, &["update-ref", &aref, &target])?;
    }
    dev.last_trusted
        .insert(pj.id.clone(), (m.generation, digest.clone()));
    ctx.log(&format!(
        "[{who}] fetch_project: generation {} 驗證通過，本次下載並套用 {applied} 個物件",
        m.generation
    ));
    Ok(Fetched {
        storage_head: Some(head),
        manifest: Some((m, digest)),
        published: Some(target),
    })
}

// ───────────────────────── 狀態判定 ─────────────────────────

#[derive(Debug, Clone, PartialEq)]
pub enum Relation {
    Equal,
    Ahead(u64),
    Behind(u64),
    Diverged(u64, u64),
    Unrelated,
}

/// 以 merge-base 與 rev-list --left-right --count 判定；不看日期。
pub fn classify(ctx: &Ctx, repo: &Path, who: &str, local: &str, remote: &str) -> Res<Relation> {
    if local == remote {
        return Ok(Relation::Equal);
    }
    let mb = ctx.git(repo, who, &["merge-base", local, remote]);
    match mb.code {
        0 => {}
        1 => return Ok(Relation::Unrelated),
        _ => return Err(format!("merge-base 失敗: {}", mb.stderr.trim())),
    }
    let out = ctx.git_ok(
        repo,
        who,
        &[
            "rev-list",
            "--left-right",
            "--count",
            &format!("{local}...{remote}"),
        ],
    )?;
    let nums: Vec<u64> = out
        .split_whitespace()
        .filter_map(|x| x.parse().ok())
        .collect();
    let (a, b) = match nums.as_slice() {
        [a, b] => (*a, *b),
        _ => return Err(format!("rev-list 輸出無法解析: {out}")),
    };
    let rel = match (a, b) {
        (0, 0) => Relation::Equal,
        (a, 0) => Relation::Ahead(a),
        (0, b) => Relation::Behind(b),
        (a, b) => Relation::Diverged(a, b),
    };
    // 交叉檢查：is-ancestor 必須與計數一致
    let anc_remote = is_ancestor(ctx, repo, who, remote, local)?;
    let anc_local = is_ancestor(ctx, repo, who, local, remote)?;
    let consistent = match rel {
        Relation::Ahead(_) => anc_remote && !anc_local,
        Relation::Behind(_) => anc_local && !anc_remote,
        Relation::Diverged(..) => !anc_local && !anc_remote,
        _ => true,
    };
    if !consistent {
        return Err("狀態判定交叉檢查不一致".into());
    }
    Ok(rel)
}

/// Fetch 後回報本機分支相對於已發布版本的關係；None = 尚未發布。
pub fn status(ctx: &Ctx, dev: &mut Device, repo: &Path, pj: &Project) -> Res<Option<Relation>> {
    let f = fetch_project(ctx, dev, repo, pj)?;
    let Some(r) = f.published else {
        return Ok(None);
    };
    let local = ctx.git_ok(repo, &dev.name, &["rev-parse", &pj.branch_ref()])?;
    Ok(Some(classify(ctx, repo, &dev.name, &local, &r)?))
}

// ───────────────────────── Push ─────────────────────────

#[derive(Debug, Clone, PartialEq)]
pub enum PushOutcome {
    Published { generation: u64, kind: String },
    NothingToPush,
    RefusedBehind(u64),
    RefusedDiverged(u64, u64),
    RefusedUnrelated,
    GaveUp,
}

#[derive(Clone)]
pub struct Plan {
    pub commit: String,
    pub generation: u64,
    pub kind: String,
    pub base: Option<String>,
    pub local_sha: String,
    pub bundle_len: u64,
    pub pack_objects: u32,
    pub prerequisites: Vec<String>,
    pub bundle_heads: Vec<(String, String)>,
}

pub enum Planned {
    Ready(Plan),
    Stop(PushOutcome),
}

pub struct PushReport {
    pub outcome: PushOutcome,
    pub attempts: u32,
    pub rejections: Vec<String>,
    pub plan: Option<Plan>,
}

/// 讀取 storage 最新 head、判定狀態、建立 bundle、加密、簽 manifest，並在鏡像內組出待發布 commit。
pub fn plan_push(ctx: &Ctx, dev: &mut Device, repo: &Path, pj: &Project) -> Res<Planned> {
    let f = fetch_project(ctx, dev, repo, pj)?;
    let who = dev.name.clone();
    let bref = pj.branch_ref();
    let local = ctx.git_ok(repo, &who, &["rev-parse", "--verify", &bref])?;
    let (base, prev) = match (&f.published, &f.manifest) {
        (Some(r), Some((m, d))) => match classify(ctx, repo, &who, &local, r)? {
            Relation::Equal => return Ok(Planned::Stop(PushOutcome::NothingToPush)),
            Relation::Ahead(_) => (Some(r.clone()), Some((m.clone(), d.clone()))),
            Relation::Behind(n) => return Ok(Planned::Stop(PushOutcome::RefusedBehind(n))),
            Relation::Diverged(a, b) => {
                return Ok(Planned::Stop(PushOutcome::RefusedDiverged(a, b)))
            }
            Relation::Unrelated => return Ok(Planned::Stop(PushOutcome::RefusedUnrelated)),
        },
        _ => (None, None),
    };
    let object_id = rand_hex(16);
    let bf = dev.tmp.join(format!("push-{object_id}.bundle"));
    // 完整：明確 allowlist ref（不用 --all）；增量：以已發布的實際 SHA 為排除範圍
    let range = match &base {
        Some(b) => format!("{b}..{bref}"),
        None => bref.clone(),
    };
    let created = ctx.git_ok(repo, &who, &["bundle", "create", p2s(&bf), &range]);
    let bytes = created.and_then(|_| std::fs::read(&bf).map_err(|e| e.to_string()));
    let _ = std::fs::remove_file(&bf);
    let bytes = bytes?;
    let (pre, heads, pack_objects) = parse_bundle(&bytes)?;
    if heads != vec![(local.clone(), bref.clone())] {
        return Err(format!("bundle 內含非預期 refs: {heads:?}"));
    }
    // 前置 commit 必須全部可由已發布的 base 到達（接收端才保證補得齊）；完整 bundle 不得有前置
    match &base {
        None if !pre.is_empty() => {
            return Err(format!("完整 bundle 不應有 prerequisites: {pre:?}"))
        }
        Some(b) => {
            if pre.is_empty() {
                return Err("增量 bundle 缺少 prerequisites".into());
            }
            for p in &pre {
                if !is_ancestor(ctx, repo, &who, p, b)? {
                    return Err(format!("bundle prerequisite {p} 不在已發布歷史內"));
                }
            }
        }
        _ => {}
    }
    let cipher = age_encrypt(&bytes, &dev.trust.recipients)?;
    let kind = if base.is_some() {
        "incremental"
    } else {
        "full"
    }
    .to_string();
    let entry = ObjectEntry {
        object_id: object_id.clone(),
        kind: kind.clone(),
        ciphertext_sha256: sha256_hex(&cipher),
        plaintext_sha256: sha256_hex(&bytes),
        plaintext_len: bytes.len() as u64,
        prerequisites: pre.clone(),
        refs: BTreeMap::from([(bref.clone(), local.clone())]),
    };
    let mut objects = prev
        .as_ref()
        .map(|(m, _)| m.objects.clone())
        .unwrap_or_default();
    objects.push(entry);
    let generation = prev.as_ref().map(|(m, _)| m.generation + 1).unwrap_or(1);
    let payload = ManifestPayload {
        schema_version: 1,
        project_id: pj.id.clone(),
        generation,
        previous_manifest_digest: prev.as_ref().map(|(_, d)| d.clone()),
        objects,
        target_refs: BTreeMap::from([(bref.clone(), local.clone())]),
        device_id: dev.device_id.clone(),
        operation_id: uuid::Uuid::new_v4().to_string(),
        created_at: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs().to_string())
            .unwrap_or_default(),
    };
    let (plain, _digest) = crypto::seal(&payload, &dev.signing, &dev.device_id)?;
    let mcipher = age_encrypt(&plain, &dev.trust.recipients)?;
    // 密文物件與 manifest 同在一個 commit → 原子發布
    let commit = build_commit(
        ctx,
        &dev.mirror,
        &who,
        f.storage_head.as_deref(),
        &[
            (pj.object_path(&object_id), cipher),
            (pj.manifest_path(), mcipher),
        ],
        &dev.tmp,
    )?;
    Ok(Planned::Ready(Plan {
        commit,
        generation,
        kind,
        base,
        local_sha: local,
        bundle_len: bytes.len() as u64,
        pack_objects,
        prerequisites: pre,
        bundle_heads: heads,
    }))
}

/// 正常 non-force push。Ok(Err(msg)) = 被遠端拒絕（需重新 fetch 與計畫）。
pub fn try_publish(
    ctx: &Ctx,
    mirror: &Path,
    who: &str,
    url: &str,
    commit: &str,
) -> Result<(), String> {
    let spec = format!("{commit}:{STORAGE_BRANCH}");
    let o = ctx.git(mirror, who, &["push", "--porcelain", url, &spec]);
    if o.ok() {
        Ok(())
    } else {
        Err(o.all())
    }
}

/// 發布後再讀回遠端：確認我方 commit 已在 storage 歷史中、manifest 可讀且目標正確。
pub fn confirm_publish(
    ctx: &Ctx,
    dev: &mut Device,
    repo: &Path,
    pj: &Project,
    plan: &Plan,
) -> Res<()> {
    let f = fetch_project(ctx, dev, repo, pj)?;
    let head = f.storage_head.ok_or("發布後 storage 無 head")?;
    if !is_ancestor(ctx, &dev.mirror, &dev.name, &plan.commit, &head)? {
        return Err("發布後遠端歷史不含我方 commit".into());
    }
    let (m, _) = f.manifest.ok_or("發布後 manifest 不可讀")?;
    if m.generation < plan.generation {
        return Err("發布後 manifest generation 倒退".into());
    }
    Ok(())
}

pub type Hook<'a> = Option<&'a mut dyn FnMut() -> Res<()>>;

/// Push：僅 ahead（或首次發布）允許。被拒即重新 fetch、重新計畫，最多三次；不 force、不合併 manifest。
/// `hook` 僅供測試：在第一次計畫完成、push 之前注入另一裝置的發布以重現競態。
pub fn push(
    ctx: &Ctx,
    dev: &mut Device,
    repo: &Path,
    pj: &Project,
    mut hook: Hook,
) -> Res<PushReport> {
    let mut rejections = vec![];
    let mut last = None;
    for attempt in 1..=3u32 {
        let plan = match plan_push(ctx, dev, repo, pj)? {
            Planned::Stop(o) => {
                return Ok(PushReport {
                    outcome: o,
                    attempts: attempt,
                    rejections,
                    plan: last,
                })
            }
            Planned::Ready(p) => p,
        };
        if attempt == 1 {
            if let Some(h) = hook.as_mut() {
                h()?;
            }
        }
        last = Some(plan.clone());
        match try_publish(ctx, &dev.mirror, &dev.name, &dev.storage_url, &plan.commit) {
            Ok(()) => {
                confirm_publish(ctx, dev, repo, pj, &plan)?;
                return Ok(PushReport {
                    outcome: PushOutcome::Published {
                        generation: plan.generation,
                        kind: plan.kind.clone(),
                    },
                    attempts: attempt,
                    rejections,
                    plan: Some(plan),
                });
            }
            Err(msg) => {
                ctx.log(&format!(
                    "[{}] push 被拒（第 {attempt} 次），重新 fetch 並重新計畫",
                    dev.name
                ));
                rejections.push(msg);
            }
        }
    }
    Ok(PushReport {
        outcome: PushOutcome::GaveUp,
        attempts: 3,
        rejections,
        plan: last,
    })
}

// ───────────────────────── Pull ─────────────────────────

#[derive(Debug, Clone, PartialEq)]
pub enum PullOutcome {
    NothingPublished,
    Initialized(String),
    UpToDate,
    FastForwarded { from: String, to: String },
    LocalAhead(u64),
    RefusedDiverged(u64, u64),
    RefusedUnrelated,
    RefusedDirty,
    RefusedNotOnBranch,
}

/// Pull：fetch 到隔離 ref 後，僅在「目前分支 = 選定分支、工作區乾淨、可 fast-forward」時 `merge --ff-only`。
pub fn pull(ctx: &Ctx, dev: &mut Device, repo: &Path, pj: &Project) -> Res<PullOutcome> {
    let f = fetch_project(ctx, dev, repo, pj)?;
    let Some(remote) = f.published else {
        return Ok(PullOutcome::NothingPublished);
    };
    let who = dev.name.clone();
    let bref = pj.branch_ref();
    let aref = pj.amagi_ref();
    let on_branch = ctx.git(repo, &who, &["symbolic-ref", "-q", "HEAD"]).text() == bref;
    let Some(local) = rev_parse_opt(ctx, repo, &who, &bref) else {
        // 新裝置：分支尚未誕生
        if !on_branch {
            return Ok(PullOutcome::RefusedNotOnBranch);
        }
        if !ctx
            .git_ok(repo, &who, &["status", "--porcelain"])?
            .is_empty()
        {
            return Ok(PullOutcome::RefusedDirty);
        }
        ctx.git_ok(repo, &who, &["merge", "--ff-only", &aref])?;
        return Ok(PullOutcome::Initialized(remote));
    };
    match classify(ctx, repo, &who, &local, &remote)? {
        Relation::Equal => Ok(PullOutcome::UpToDate),
        Relation::Ahead(n) => Ok(PullOutcome::LocalAhead(n)),
        Relation::Diverged(a, b) => Ok(PullOutcome::RefusedDiverged(a, b)),
        Relation::Unrelated => Ok(PullOutcome::RefusedUnrelated),
        Relation::Behind(_) => {
            if !on_branch {
                return Ok(PullOutcome::RefusedNotOnBranch);
            }
            if !ctx
                .git_ok(repo, &who, &["status", "--porcelain"])?
                .is_empty()
            {
                return Ok(PullOutcome::RefusedDirty);
            }
            // 復原用安全 ref，再 fast-forward
            ctx.git_ok(
                repo,
                &who,
                &[
                    "update-ref",
                    &format!("refs/amagi/safety/{}", pj.branch),
                    &local,
                ],
            )?;
            ctx.git_ok(repo, &who, &["merge", "--ff-only", &aref])?;
            Ok(PullOutcome::FastForwarded {
                from: local,
                to: remote,
            })
        }
    }
}
