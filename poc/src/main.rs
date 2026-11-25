//! Amagi Sync M0 隔離技術可行性驗證。
//! 只使用合成 repo、測試金鑰與本機 bare repo（充當 storage remote）；不連線任何外部服務。
//! 重跑：`cargo run --manifest-path poc/Cargo.toml`

#![allow(clippy::type_complexity, clippy::too_many_arguments)]

mod crypto;
mod gitx;
mod sync;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Barrier;

use ed25519_dalek::{Signer, SigningKey};

use crypto::{age_decrypt, age_encrypt, sha256_hex, ManifestPayload, ObjectEntry, SignedManifest};
use gitx::{p2s, url_of, Ctx, Res};
use sync::*;

const MARKER: &str = "AMAGI-SYNTH-PLAINTEXT-MARKER";

struct Rep {
    rows: Vec<(String, String, bool, String)>,
    lines: Vec<String>,
}

impl Rep {
    fn say(&mut self, s: impl AsRef<str>) {
        println!("{}", s.as_ref());
        self.lines.push(s.as_ref().to_string());
    }
    fn ck(&mut self, id: &str, desc: &str, pass: bool, detail: impl Into<String>) {
        let detail = detail.into();
        self.say(format!(
            "  [{}] {id} {desc} — {detail}",
            if pass { "PASS" } else { "FAIL" }
        ));
        self.rows
            .push((id.to_string(), desc.to_string(), pass, detail));
    }
}

fn s8(s: &str) -> &str {
    &s[..s.len().min(8)]
}

fn text(n: &str) -> Vec<u8> {
    format!("{MARKER}\n{n}\n").into_bytes()
}

fn init_repo(ctx: &Ctx, dir: &Path, who: &str) -> Res<()> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    ctx.git_ok(dir, who, &["init", "-q", "-b", "main"])?;
    Ok(())
}

fn commit_file(
    ctx: &Ctx,
    repo: &Path,
    dev: &str,
    rel: &str,
    content: &[u8],
    msg: &str,
) -> Res<String> {
    let p = repo.join(rel);
    if let Some(parent) = p.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    std::fs::write(&p, content).map_err(|e| e.to_string())?;
    ctx.git_ok(repo, dev, &["add", "--", rel])?;
    user_git(ctx, repo, dev, &["commit", "-q", "-m", msg])?;
    ctx.git_ok(repo, dev, &["rev-parse", "HEAD"])
}

/// 模擬「使用者本人」在 SourceTree／原生 Git 的操作（帶裝置作者身份）。
fn user_git(ctx: &Ctx, repo: &Path, dev: &str, args: &[&str]) -> Res<()> {
    let name = format!("Device {dev}");
    let email = format!("{}@poc.invalid", dev.to_lowercase());
    let env = [
        ("GIT_AUTHOR_NAME", name.as_str()),
        ("GIT_AUTHOR_EMAIL", email.as_str()),
        ("GIT_COMMITTER_NAME", name.as_str()),
        ("GIT_COMMITTER_EMAIL", email.as_str()),
    ];
    let o = ctx.git_full(repo, dev, args, &env);
    if o.ok() {
        Ok(())
    } else {
        Err(format!("git {:?} 失敗: {}", args, o.all()))
    }
}

fn wt_hash(repo: &Path) -> String {
    fn walk(base: &Path, dir: &Path, out: &mut Vec<(String, String)>) {
        let Ok(rd) = std::fs::read_dir(dir) else {
            return;
        };
        for e in rd.flatten() {
            let p = e.path();
            if p.file_name().map(|n| n == ".git").unwrap_or(false) {
                continue;
            }
            if p.is_dir() {
                walk(base, &p, out);
            } else {
                let rel = p
                    .strip_prefix(base)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/");
                out.push((rel, sha256_hex(&std::fs::read(&p).unwrap_or_default())));
            }
        }
    }
    let mut v = vec![];
    walk(repo, repo, &mut v);
    v.sort();
    sha256_hex(format!("{v:?}").as_bytes())
}

#[derive(Debug, PartialEq, Clone)]
struct Snap {
    head: String,
    branch: String,
    tree: String,
    refs: String,
    status: String,
    wt: String,
}

fn snap(ctx: &Ctx, repo: &Path, who: &str) -> Res<Snap> {
    Ok(Snap {
        head: rev_parse_opt(ctx, repo, who, "HEAD").unwrap_or_else(|| "(unborn)".into()),
        branch: rev_parse_opt(ctx, repo, who, "refs/heads/main").unwrap_or_else(|| "(none)".into()),
        tree: rev_parse_opt(ctx, repo, who, "HEAD^{tree}").unwrap_or_else(|| "(unborn)".into()),
        refs: ctx.git_ok(
            repo,
            who,
            &["for-each-ref", "--format=%(refname) %(objectname)"],
        )?,
        status: ctx.git_ok(repo, who, &["status", "--porcelain"])?,
        wt: wt_hash(repo),
    })
}

/// 工作區層面是否不變（HEAD、分支、tree、index/工作區狀態、檔案內容）；隔離 ref 可變。
fn same_workspace(a: &Snap, b: &Snap) -> bool {
    a.head == b.head
        && a.branch == b.branch
        && a.tree == b.tree
        && a.status == b.status
        && a.wt == b.wt
}

fn fsck(ctx: &Ctx, repo: &Path, who: &str) -> bool {
    ctx.git(repo, who, &["fsck", "--full", "--strict"]).ok()
}

fn count(ctx: &Ctx, repo: &Path, who: &str, args: &[&str]) -> Res<u64> {
    ctx.git_ok(repo, who, args)?
        .parse::<u64>()
        .map_err(|e| e.to_string())
}

/// 比對兩份 repo：commit SHA、tree SHA、選定 refs（main 與已發布隔離 ref）、fsck。
fn check_same(
    ctx: &Ctx,
    rep: &mut Rep,
    id: &str,
    label: &str,
    ra: &Path,
    wa: &str,
    rb: &Path,
    wb: &str,
) -> Res<()> {
    let g =
        |r: &Path, w: &str, rev: &str| rev_parse_opt(ctx, r, w, rev).unwrap_or_else(|| "?".into());
    let (ha, hb) = (g(ra, wa, "refs/heads/main"), g(rb, wb, "refs/heads/main"));
    let (ta, tb) = (
        g(ra, wa, "refs/heads/main^{tree}"),
        g(rb, wb, "refs/heads/main^{tree}"),
    );
    let (pa, pb) = (
        g(ra, wa, "refs/remotes/amagi/main"),
        g(rb, wb, "refs/remotes/amagi/main"),
    );
    let (fa, fb) = (fsck(ctx, ra, wa), fsck(ctx, rb, wb));
    let ok = ha == hb && ta == tb && pa == ha && pb == hb && fa && fb && ha != "?";
    rep.ck(
        id,
        label,
        ok,
        format!(
            "commit {wa}={} {wb}={} | tree {}={} | amagi-ref {}/{} | fsck {wa}={fa} {wb}={fb}",
            s8(&ha),
            s8(&hb),
            s8(&ta),
            s8(&tb),
            s8(&pa),
            s8(&pb)
        ),
    );
    Ok(())
}

fn paired(devs: &[&Device]) -> Trust {
    Trust {
        recipients: devs.iter().map(|d| d.identity.to_public()).collect(),
        signers: devs
            .iter()
            .map(|d| (d.device_id.clone(), d.signing.verifying_key()))
            .collect(),
    }
}

fn first_reject_line(r: &PushReport) -> String {
    r.rejections
        .first()
        .map(|m| {
            m.lines()
                .find(|l| l.contains("rejected") || l.contains('!'))
                .unwrap_or("")
                .trim()
                .replace('\t', " ")
        })
        .unwrap_or_default()
}

/// 在 storage 的副本上模擬「對 storage 有寫入權的攻擊者」：以新 commit 置換指定檔案。
fn tamper_storage(
    ctx: &Ctx,
    real_url: &str,
    tag: &str,
    files: &[(String, Vec<u8>)],
) -> Res<String> {
    let dir = ctx.root.join(format!("storage-tampered-{tag}.git"));
    ctx.git_ok(
        &ctx.root,
        "attacker",
        &["clone", "--bare", "-q", real_url, p2s(&dir)],
    )?;
    let head = ctx.git_ok(&dir, "attacker", &["rev-parse", STORAGE_BRANCH])?;
    let scratch = ctx.root.join("tmp-attacker");
    std::fs::create_dir_all(&scratch).map_err(|e| e.to_string())?;
    let c = build_commit(ctx, &dir, "attacker", Some(&head), files, &scratch)?;
    ctx.git_ok(&dir, "attacker", &["update-ref", STORAGE_BRANCH, &c, &head])?;
    Ok(url_of(&dir))
}

/// 複製一份 storage（bare），供模擬對 storage 有寫入權者的破壞。
fn storage_copy(ctx: &Ctx, real_url: &str, tag: &str) -> Res<PathBuf> {
    let dir = ctx.root.join(format!("storage-tampered-{tag}.git"));
    ctx.git_ok(
        &ctx.root,
        "attacker",
        &["clone", "--bare", "-q", real_url, p2s(&dir)],
    )?;
    Ok(dir)
}

/// 在 storage 副本上新增一個 fast-forward commit：移除指定路徑，其餘檔案（含密文物件）原樣保留。
fn drop_path_commit(ctx: &Ctx, dir: &Path, path: &str) -> Res<()> {
    let head = ctx.git_ok(dir, "attacker", &["rev-parse", STORAGE_BRANCH])?;
    let listing = ctx.git_ok(dir, "attacker", &["ls-tree", "-r", &head])?;
    let scratch = ctx.root.join("tmp-attacker");
    std::fs::create_dir_all(&scratch).map_err(|e| e.to_string())?;
    let idx = scratch.join(format!("index-{}", rand_hex(6)));
    let env = [("GIT_INDEX_FILE", p2s(&idx))];
    let run = |args: &[&str]| -> Res<String> {
        let o = ctx.git_full(dir, "attacker", args, &env);
        if o.ok() {
            Ok(o.text())
        } else {
            Err(format!("git {:?} 失敗: {}", args, o.stderr.trim()))
        }
    };
    let result = (|| {
        run(&["read-tree", "--empty"])?;
        let mut removed = false;
        for line in listing.lines() {
            let (meta, p) = line.split_once('\t').ok_or("ls-tree 輸出無法解析")?;
            let f: Vec<&str> = meta.split(' ').collect();
            if p == path {
                removed = true;
                continue;
            }
            run(&[
                "update-index",
                "--add",
                "--cacheinfo",
                &format!("{},{},{p}", f[0], f[2]),
            ])?;
        }
        if !removed {
            return Err(format!("副本內找不到 {path}"));
        }
        let tree = run(&["write-tree"])?;
        run(&["commit-tree", &tree, "-p", &head, "-m", STORAGE_MSG])
    })();
    let _ = std::fs::remove_file(&idx);
    let c = result?;
    ctx.git_ok(dir, "attacker", &["update-ref", STORAGE_BRANCH, &c, &head])?;
    Ok(())
}

fn flip(mut v: Vec<u8>, at: usize) -> Vec<u8> {
    v[at] ^= 0x01;
    v
}

fn tmp_leftovers(ctx: &Ctx) -> Vec<String> {
    let mut out = vec![];
    if let Ok(rd) = std::fs::read_dir(&ctx.root) {
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().to_string();
            if n.starts_with("tmp-") {
                if let Ok(inner) = std::fs::read_dir(e.path()) {
                    for f in inner.flatten() {
                        out.push(format!("{n}/{}", f.file_name().to_string_lossy()));
                    }
                }
            }
        }
    }
    out
}

fn run(ctx: &Ctx, rep: &mut Rep) -> Res<()> {
    let root = ctx.root.clone();
    let storage = root.join("storage-remote.git");
    ctx.git_ok(
        &root,
        "setup",
        &["init", "--bare", "-q", "-b", "main", p2s(&storage)],
    )?;
    let url = url_of(&storage);

    // 裝置：A、B 為主要往返；C 之後被撤銷；U 持有無共同歷史的 repo；X 未配對（錯誤金鑰）
    let mut a = Device::new(ctx, "A", &url)?;
    let mut b = Device::new(ctx, "B", &url)?;
    let mut c = Device::new(ctx, "C", &url)?;
    let mut u = Device::new(ctx, "U", &url)?;
    let mut x = Device::new(ctx, "X", &url)?;
    let t = paired(&[&a, &b, &c, &u]);
    a.trust = t.clone();
    b.trust = t.clone();
    c.trust = t.clone();
    u.trust = t.clone();
    x.trust = t.clone(); // X 知道公鑰，但自己不是 recipient

    let p1 = Project {
        id: uuid::Uuid::new_v4().to_string(),
        branch: "main".into(),
    };
    let mut publishes: u64 = 0;
    let mut gen1: u64 = 0;

    // ═════════ G01 初次完整 bundle，新裝置還原 ═════════
    rep.say("\n== G01 初次完整 bundle、新裝置還原 ==");
    let ra = root.join("device A").join("synthetic-alpha");
    init_repo(ctx, &ra, "A")?;
    commit_file(
        ctx,
        &ra,
        "A",
        "README.md",
        &text("synthetic project alpha"),
        "init: readme",
    )?;
    commit_file(ctx, &ra, "A", "src/app.txt", &text("line 1"), "feat: app")?;
    let mut bin = Vec::with_capacity(4096);
    let mut s: u32 = 0x1234_5678;
    for _ in 0..4096 {
        s = s.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        bin.push((s >> 24) as u8);
    }
    commit_file(ctx, &ra, "A", "assets/blob.bin", &bin, "feat: binary asset")?;
    commit_file(
        ctx,
        &ra,
        "A",
        "docs/說明 文件.md",
        &text("含空格與中文的路徑"),
        "docs: 中文 路徑",
    )?;
    // 不在 allowlist 內的分支與 tag：不得被帶出
    ctx.git_ok(&ra, "A", &["checkout", "-q", "-b", "private-wip"])?;
    let wip = commit_file(
        ctx,
        &ra,
        "A",
        "wip-not-selected.txt",
        &text("must not leave device"),
        "wip: local only",
    )?;
    ctx.git_ok(&ra, "A", &["tag", "v-local-only"])?;
    ctx.git_ok(&ra, "A", &["checkout", "-q", "main"])?;

    let r = push(ctx, &mut a, &ra, &p1, None)?;
    let plan = r.plan.clone().ok_or("no plan")?;
    let full_objs = count(
        ctx,
        &ra,
        "A",
        &["rev-list", "--objects", "--count", "refs/heads/main"],
    )?;
    gen1 += 1;
    publishes += 1;
    rep.ck(
        "G01",
        "首次發布為完整 bundle，僅含 allowlist ref",
        r.outcome
            == PushOutcome::Published {
                generation: 1,
                kind: "full".into(),
            }
            && plan.prerequisites.is_empty()
            && plan.bundle_heads.len() == 1
            && plan.bundle_heads[0].1 == "refs/heads/main"
            && plan.pack_objects as u64 == full_objs,
        format!(
            "outcome={:?} bundle={}B pack物件={} (rev-list --objects main={}) heads={:?}",
            r.outcome,
            plan.bundle_len,
            plan.pack_objects,
            full_objs,
            plan.bundle_heads
                .iter()
                .map(|h| h.1.as_str())
                .collect::<Vec<_>>()
        ),
    );

    let rb = root.join("device B").join("restored-alpha");
    init_repo(ctx, &rb, "B")?;
    let o = pull(ctx, &mut b, &rb, &p1)?;
    rep.ck(
        "G01",
        "新裝置（空目錄）Pull 還原",
        matches!(o, PullOutcome::Initialized(_)),
        format!("{o:?}"),
    );
    check_same(
        ctx,
        rep,
        "G01",
        "A 與新裝置 B：commit／tree／refs／fsck",
        &ra,
        "A",
        &rb,
        "B",
    )?;
    let refs_b = ctx.git_ok(&rb, "B", &["for-each-ref", "--format=%(refname)"])?;
    let wip_absent = !ctx.git(&rb, "B", &["cat-file", "-e", &wip]).ok();
    rep.ck(
        "G01",
        "B 只得到選定 refs；未選分支／tag 的 commit 不存在",
        refs_b.lines().collect::<Vec<_>>() == vec!["refs/heads/main", "refs/remotes/amagi/main"]
            && wip_absent,
        format!(
            "B refs=[{}] private-wip commit {} 存在於 B={}",
            refs_b.replace('\n', ", "),
            s8(&wip),
            !wip_absent
        ),
    );
    rep.ck(
        "G01",
        "工作區檔案內容雜湊一致（含 binary、中文空格路徑）",
        wt_hash(&ra) == wt_hash(&rb),
        format!("wt={}", s8(&wt_hash(&rb))),
    );

    // ═════════ G02 A→B→A 多輪增量 ═════════
    rep.say("\n== G02 A→B→A 多輪增量 ==");
    let mut expected_commits = count(ctx, &ra, "A", &["rev-list", "--count", "refs/heads/main"])?;
    for round in 1..=3 {
        // B 開發 → Push（增量）→ A Pull
        commit_file(
            ctx,
            &rb,
            "B",
            &format!("src/b-round{round}.txt"),
            &text(&format!("B round {round}")),
            &format!("feat: B round {round}"),
        )?;
        expected_commits += 1;
        let r = push(ctx, &mut b, &rb, &p1, None)?;
        gen1 += 1;
        publishes += 1;
        incr_check(
            ctx,
            rep,
            &format!("B→storage 第 {round} 輪"),
            &rb,
            "B",
            &r,
            gen1,
            full_objs,
        )?;
        let o = pull(ctx, &mut a, &ra, &p1)?;
        rep.ck(
            "G02",
            &format!("A Pull 第 {round} 輪為 fast-forward"),
            matches!(o, PullOutcome::FastForwarded { .. }),
            format!("{o:?}").chars().take(90).collect::<String>(),
        );
        check_same(
            ctx,
            rep,
            "G02",
            &format!("第 {round} 輪 B→A 後一致"),
            &ra,
            "A",
            &rb,
            "B",
        )?;
        // A 開發兩個 commit → Push（增量）→ B Pull
        commit_file(
            ctx,
            &ra,
            "A",
            "src/app.txt",
            &text(&format!("line 1\nA edit round {round}")),
            &format!("fix: A edit {round}"),
        )?;
        commit_file(
            ctx,
            &ra,
            "A",
            &format!("src/a-round{round}.txt"),
            &text(&format!("A round {round}")),
            &format!("feat: A round {round}"),
        )?;
        expected_commits += 2;
        let r = push(ctx, &mut a, &ra, &p1, None)?;
        gen1 += 1;
        publishes += 1;
        incr_check(
            ctx,
            rep,
            &format!("A→storage 第 {round} 輪"),
            &ra,
            "A",
            &r,
            gen1,
            full_objs,
        )?;
        let o = pull(ctx, &mut b, &rb, &p1)?;
        rep.ck(
            "G02",
            &format!("B Pull 第 {round} 輪為 fast-forward"),
            matches!(o, PullOutcome::FastForwarded { .. }),
            format!("{o:?}").chars().take(90).collect::<String>(),
        );
        check_same(
            ctx,
            rep,
            "G02",
            &format!("第 {round} 輪 A→B 後一致"),
            &ra,
            "A",
            &rb,
            "B",
        )?;
    }
    let (ca, cb) = (
        count(ctx, &ra, "A", &["rev-list", "--count", "refs/heads/main"])?,
        count(ctx, &rb, "B", &["rev-list", "--count", "refs/heads/main"])?,
    );
    let (ma, mb) = (
        count(
            ctx,
            &ra,
            "A",
            &["rev-list", "--merges", "--count", "refs/heads/main"],
        )?,
        count(
            ctx,
            &rb,
            "B",
            &["rev-list", "--merges", "--count", "refs/heads/main"],
        )?,
    );
    let (la, lb) = (
        ctx.git_ok(&ra, "A", &["rev-list", "refs/heads/main"])?,
        ctx.git_ok(&rb, "B", &["rev-list", "refs/heads/main"])?,
    );
    rep.ck(
        "G02",
        "歷史完整且無多餘 merge commit",
        ca == expected_commits && cb == expected_commits && ma == 0 && mb == 0 && la == lb,
        format!("commit 數 A={ca} B={cb} 預期={expected_commits}；merge commit A={ma} B={mb}；rev-list 完全相同={}", la == lb),
    );

    // ═════════ S01 正確／錯誤／撤銷金鑰 ═════════
    rep.say("\n== S01 正確／錯誤／撤銷金鑰 ==");
    let head = storage_fetch(ctx, &a)?.ok_or("no storage head")?;
    let (m, _) = read_manifest(ctx, &a, &p1, &head)?.ok_or("no manifest")?;
    let mc = read_storage_blob(ctx, &a, &head, &p1.manifest_path())?;
    let last = m.objects.last().ok_or("no object")?.clone();
    let oc = read_storage_blob(ctx, &a, &head, &p1.object_path(&last.object_id))?;
    let good_m = age_decrypt(&mc, &b.identity);
    let good_o = age_decrypt(&oc, &b.identity);
    rep.ck(
        "S01",
        "正確金鑰可解密 manifest 與 bundle，明文 digest 相符",
        good_m.is_ok()
            && good_o
                .as_ref()
                .map(|p| sha256_hex(p) == last.plaintext_sha256)
                .unwrap_or(false),
        format!(
            "manifest.age {}B、object {}B → 明文 bundle sha256={}",
            mc.len(),
            oc.len(),
            s8(&last.plaintext_sha256)
        ),
    );
    let (bad_m, bad_o) = (age_decrypt(&mc, &x.identity), age_decrypt(&oc, &x.identity));
    rep.ck(
        "S01",
        "錯誤金鑰解密安全失敗（無部分明文）",
        bad_m.is_err() && bad_o.is_err(),
        format!(
            "manifest → {:?}；object → {:?}",
            bad_m.as_ref().err(),
            bad_o.as_ref().err()
        ),
    );
    let rx = root.join("device X").join("should-stay-empty");
    init_repo(ctx, &rx, "X")?;
    let xr = pull(ctx, &mut x, &rx, &p1);
    let xs = snap(ctx, &rx, "X")?;
    rep.ck(
        "S01",
        "未配對裝置 Pull 被拒，repo 保持空白",
        xr.is_err() && xs.head == "(unborn)" && xs.refs.is_empty() && xs.status.is_empty(),
        format!(
            "err={:?} head={} refs='{}'",
            xr.as_ref().err(),
            xs.head,
            xs.refs
        ),
    );
    let c_before = age_decrypt(&mc, &c.identity).is_ok();
    // 撤銷 C：之後的發布不再把 C 列為 recipient，也不再信任其簽章
    let t2 = paired(&[&a, &b, &u]);
    a.trust = t2.clone();
    b.trust = t2.clone();
    u.trust = t2.clone();
    commit_file(
        ctx,
        &ra,
        "A",
        "src/after-revoke.txt",
        &text("published after revoking C"),
        "feat: after revoke",
    )?;
    expected_commits += 1;
    let r = push(ctx, &mut a, &ra, &p1, None)?;
    gen1 += 1;
    publishes += 1;
    let head2 = storage_fetch(ctx, &a)?.ok_or("no storage head")?;
    let (m2, _) = read_manifest(ctx, &a, &p1, &head2)?.ok_or("no manifest")?;
    let mc2 = read_storage_blob(ctx, &a, &head2, &p1.manifest_path())?;
    let last2 = m2.objects.last().ok_or("no object")?.clone();
    let oc2 = read_storage_blob(ctx, &a, &head2, &p1.object_path(&last2.object_id))?;
    let (cm, co) = (
        age_decrypt(&mc2, &c.identity),
        age_decrypt(&oc2, &c.identity),
    );
    rep.ck(
        "S01",
        "撤銷後 C 無法解密新 manifest 與新 bundle",
        c_before && matches!(r.outcome, PushOutcome::Published { .. }) && cm.is_err() && co.is_err() && age_decrypt(&oc2, &b.identity).is_ok(),
        format!("撤銷前 C 可解 gen{}={c_before}；gen{} manifest → {:?}；新 object → {:?}；B 仍可解=true", m.generation, m2.generation, cm.as_ref().err(), co.as_ref().err()),
    );
    rep.ck(
        "S01",
        "（已知限制）撤銷前的舊密文 C 仍可解",
        age_decrypt(&oc, &c.identity).is_ok(),
        "舊 object 以含 C 的 recipients 加密，撤銷無法追回——符合企劃 §6 的聲明",
    );
    let o = pull(ctx, &mut b, &rb, &p1)?;
    rep.ck(
        "S01",
        "撤銷後 B 正常 Pull",
        matches!(o, PullOutcome::FastForwarded { .. }),
        format!("{o:?}").chars().take(90).collect::<String>(),
    );
    check_same(ctx, rep, "S01", "撤銷後 A／B 仍一致", &ra, "A", &rb, "B")?;

    // ═════════ S02 密文／manifest／簽章竄改 ═════════
    rep.say("\n== S02 密文、manifest、簽章竄改 ==");
    commit_file(
        ctx,
        &ra,
        "A",
        "src/s02.txt",
        &text("payload B has not pulled yet"),
        "feat: s02 payload",
    )?;
    expected_commits += 1;
    push(ctx, &mut a, &ra, &p1, None)?;
    gen1 += 1;
    publishes += 1;
    let head3 = storage_fetch(ctx, &a)?.ok_or("no storage head")?;
    let (m3, _) = read_manifest(ctx, &a, &p1, &head3)?.ok_or("no manifest")?;
    let mc3 = read_storage_blob(ctx, &a, &head3, &p1.manifest_path())?;
    let last3 = m3.objects.last().ok_or("no object")?.clone();
    let opath = p1.object_path(&last3.object_id);
    let oc3 = read_storage_blob(ctx, &a, &head3, &opath)?;
    let mpath = p1.manifest_path();

    // 內部人士改 payload 但無法重簽：保留原簽章
    let plain3 = age_decrypt(&mc3, &a.identity)?;
    let mut env: SignedManifest = serde_json::from_slice(&plain3).map_err(|e| e.to_string())?;
    env.payload_json = env.payload_json.replace(
        &format!("\"generation\":{}", m3.generation),
        &format!("\"generation\":{}", m3.generation + 1),
    );
    let edited = age_encrypt(
        &serde_json::to_vec(&env).map_err(|e| e.to_string())?,
        &a.trust.recipients,
    )?;

    // 外部攻擊者：知道公鑰與 storage 路徑，自製惡意 bundle 與 manifest
    let evil_repo = root.join("attacker").join("evil");
    init_repo(ctx, &evil_repo, "attacker")?;
    let evil_sha = commit_file(
        ctx,
        &evil_repo,
        "attacker",
        "evil.txt",
        b"synthetic malicious content\n",
        "evil",
    )?;
    let evil_bundle_path = root.join("tmp-attacker-evil.bundle");
    ctx.git_ok(
        &evil_repo,
        "attacker",
        &[
            "bundle",
            "create",
            p2s(&evil_bundle_path),
            "refs/heads/main",
        ],
    )?;
    let evil_bundle = std::fs::read(&evil_bundle_path).map_err(|e| e.to_string())?;
    let _ = std::fs::remove_file(&evil_bundle_path);
    let evil_cipher = age_encrypt(&evil_bundle, &a.trust.recipients)?;
    let evil_oid = rand_hex(16);
    let evil_key = SigningKey::generate(&mut rand::rngs::OsRng);
    let forge = |claimed: &str| -> Res<Vec<u8>> {
        let payload = ManifestPayload {
            schema_version: 1,
            project_id: p1.id.clone(),
            generation: m3.generation + 1,
            previous_manifest_digest: None,
            objects: vec![ObjectEntry {
                object_id: evil_oid.clone(),
                kind: "full".into(),
                ciphertext_sha256: sha256_hex(&evil_cipher),
                plaintext_sha256: sha256_hex(&evil_bundle),
                plaintext_len: evil_bundle.len() as u64,
                prerequisites: vec![],
                refs: BTreeMap::from([("refs/heads/main".to_string(), evil_sha.clone())]),
            }],
            target_refs: BTreeMap::from([("refs/heads/main".to_string(), evil_sha.clone())]),
            device_id: claimed.to_string(),
            operation_id: uuid::Uuid::new_v4().to_string(),
            created_at: "0".into(),
        };
        let payload_json = serde_json::to_string(&payload).map_err(|e| e.to_string())?;
        let mut msg = b"amagi-sync/manifest/v1\n".to_vec();
        msg.extend_from_slice(payload_json.as_bytes());
        let env = SignedManifest {
            payload_json,
            signer_device_id: claimed.to_string(),
            signature_hex: hex::encode(evil_key.sign(&msg).to_bytes()),
        };
        age_encrypt(
            &serde_json::to_vec(&env).map_err(|e| e.to_string())?,
            &a.trust.recipients,
        )
    };
    let evil_opath = p1.object_path(&evil_oid);

    let cases: Vec<(&str, &str, Vec<(String, Vec<u8>)>, &str)> = vec![
        (
            "object-bitflip",
            "密文物件翻轉 1 bit",
            vec![(opath.clone(), flip(oc3.clone(), oc3.len() / 2))],
            "ciphertext digest mismatch",
        ),
        (
            "object-truncated",
            "密文物件截斷一半",
            vec![(opath.clone(), oc3[..oc3.len() / 2].to_vec())],
            "ciphertext digest mismatch",
        ),
        (
            "manifest-header-bitflip",
            "manifest.age 標頭翻轉 1 bit",
            vec![(mpath.clone(), flip(mc3.clone(), 40))],
            "manifest decrypt failed",
        ),
        (
            "manifest-body-bitflip",
            "manifest.age 內文翻轉 1 bit",
            vec![(mpath.clone(), flip(mc3.clone(), mc3.len() - 8))],
            "manifest decrypt failed",
        ),
        (
            "manifest-payload-edit",
            "改 manifest payload、保留原簽章",
            vec![(mpath.clone(), edited)],
            "signature verification failed",
        ),
        (
            "manifest-forged-sig",
            "偽造 manifest（冒用 A 的 device_id、攻擊者金鑰簽章）＋惡意 bundle",
            vec![
                (evil_opath.clone(), evil_cipher.clone()),
                (mpath.clone(), forge(&a.device_id)?),
            ],
            "signature verification failed",
        ),
        (
            "manifest-unknown-signer",
            "偽造 manifest（未核准的簽章者）",
            vec![
                (evil_opath.clone(), evil_cipher.clone()),
                (mpath.clone(), forge("dev-evil")?),
            ],
            "untrusted signer",
        ),
    ];
    let before = snap(ctx, &rb, "B")?;
    for (tag, desc, files, expect) in cases {
        let turl = tamper_storage(ctx, &url, tag, &files)?;
        let mut victim = b.fork_with_mirror(ctx, tag, &turl, true)?;
        let res = pull(ctx, &mut victim, &rb, &p1);
        let after = snap(ctx, &rb, "B")?;
        let leftovers = std::fs::read_dir(&victim.tmp)
            .map(|d| d.count())
            .unwrap_or(0);
        let err = res.as_ref().err().cloned().unwrap_or_default();
        rep.ck(
            "S02",
            &format!("{desc} → 拒絕且工作區不變"),
            res.is_err()
                && err.contains(expect)
                && before == after
                && leftovers == 0
                && !commit_exists(ctx, &rb, "B", &evil_sha),
            format!(
                "err=\"{}\"；HEAD／refs／status／檔案雜湊前後相同={}；殘留明文暫存={leftovers}",
                err.chars().take(110).collect::<String>(),
                before == after
            ),
        );
    }
    let o = pull(ctx, &mut b, &rb, &p1)?;
    rep.ck(
        "S02",
        "對照組：未竄改的 storage 可正常 Pull",
        matches!(o, PullOutcome::FastForwarded { .. }),
        format!("{o:?}").chars().take(90).collect::<String>(),
    );
    check_same(
        ctx,
        rep,
        "S02",
        "對照組 Pull 後 A／B 一致",
        &ra,
        "A",
        &rb,
        "B",
    )?;

    // ═════════ G04 equal／ahead／behind ═════════
    rep.say("\n== G04 狀態判定（equal／ahead／behind；diverged、unrelated 見後段）==");
    let (sa, sb) = (
        status(ctx, &mut a, &ra, &p1)?,
        status(ctx, &mut b, &rb, &p1)?,
    );
    rep.ck(
        "G04",
        "equal",
        sa == Some(Relation::Equal) && sb == Some(Relation::Equal),
        format!("A={sa:?} B={sb:?}"),
    );
    commit_file(
        ctx,
        &ra,
        "A",
        "src/g04.txt",
        &text("ahead by one"),
        "feat: g04",
    )?;
    expected_commits += 1;
    let sa = status(ctx, &mut a, &ra, &p1)?;
    rep.ck(
        "G04",
        "ahead",
        sa == Some(Relation::Ahead(1)),
        format!("A={sa:?}"),
    );
    push(ctx, &mut a, &ra, &p1, None)?;
    gen1 += 1;
    publishes += 1;
    let sb = status(ctx, &mut b, &rb, &p1)?;
    let before = snap(ctx, &rb, "B")?;
    let pr = push(ctx, &mut b, &rb, &p1, None)?;
    let after = snap(ctx, &rb, "B")?;
    rep.ck(
        "G04",
        "behind：Push 被拒、repo 不變",
        sb == Some(Relation::Behind(1))
            && pr.outcome == PushOutcome::RefusedBehind(1)
            && before == after,
        format!(
            "B={sb:?} push={:?} 前後快照相同={}",
            pr.outcome,
            before == after
        ),
    );
    let o = pull(ctx, &mut b, &rb, &p1)?;
    let sb = status(ctx, &mut b, &rb, &p1)?;
    rep.ck(
        "G04",
        "behind → Pull fast-forward → equal",
        matches!(o, PullOutcome::FastForwarded { .. }) && sb == Some(Relation::Equal),
        format!("B={sb:?}"),
    );

    // ═════════ T02 不同專案並行 Push ═════════
    rep.say("\n== T02 不同專案並行 Push ==");
    let p2 = Project {
        id: uuid::Uuid::new_v4().to_string(),
        branch: "main".into(),
    };
    let rb2 = root.join("device B").join("synthetic-beta");
    init_repo(ctx, &rb2, "B")?;
    commit_file(
        ctx,
        &rb2,
        "B",
        "beta.txt",
        &text("project beta 1"),
        "init: beta",
    )?;
    commit_file(
        ctx,
        &rb2,
        "B",
        "beta2.txt",
        &text("project beta 2"),
        "feat: beta 2",
    )?;
    commit_file(
        ctx,
        &ra,
        "A",
        "src/t02.txt",
        &text("alpha during race"),
        "feat: t02",
    )?;
    expected_commits += 1;
    // 決定性交錯：A 已依舊 head 完成計畫 → B 搶先發布另一專案 → A push 被拒 → A 重新計畫
    let mut hook_res: Option<PushReport> = None;
    let ar = {
        let mut hook = || -> Res<()> {
            hook_res = Some(push(ctx, &mut b, &rb2, &p2, None)?);
            Ok(())
        };
        push(ctx, &mut a, &ra, &p1, Some(&mut hook))?
    };
    let br = hook_res.ok_or("hook 未執行")?;
    gen1 += 1;
    publishes += 2;
    rep.ck(
        "T02",
        "B（專案二）先成功；A（專案一）被拒後重算 storage HEAD 並成功",
        br.outcome
            == PushOutcome::Published {
                generation: 1,
                kind: "full".into(),
            }
            && br.attempts == 1
            && ar.outcome
                == PushOutcome::Published {
                    generation: gen1,
                    kind: "incremental".into(),
                }
            && ar.attempts == 2
            && ar.rejections.len() == 1,
        format!(
            "B={:?} A={:?} A嘗試次數={} 拒絕訊息=\"{}\"",
            br.outcome,
            ar.outcome,
            ar.attempts,
            first_reject_line(&ar)
        ),
    );
    let both_manifests = |dev: &Device, want1: u64, want2: u64| -> Res<(bool, String)> {
        let h = storage_fetch(ctx, dev)?.ok_or("no head")?;
        let m1 = read_manifest(ctx, dev, &p1, &h)?.map(|(m, _)| m.generation);
        let m2 = read_manifest(ctx, dev, &p2, &h)?.map(|(m, _)| m.generation);
        let n = count(
            ctx,
            &storage,
            "check",
            &["rev-list", "--count", STORAGE_BRANCH],
        )?;
        let merges = count(
            ctx,
            &storage,
            "check",
            &["rev-list", "--merges", "--count", STORAGE_BRANCH],
        )?;
        Ok((
            m1 == Some(want1) && m2 == Some(want2) && merges == 0,
            format!("專案一 gen={m1:?} 專案二 gen={m2:?} storage commit 數={n} merge={merges}"),
        ))
    };
    let (ok, d) = both_manifests(&a, gen1, 1)?;
    rep.ck(
        "T02",
        "兩專案 manifest 皆存在且可驗證，storage 歷史線性",
        ok && count(
            ctx,
            &storage,
            "check",
            &["rev-list", "--count", STORAGE_BRANCH],
        )? == publishes,
        format!("{d}（預期 commit 數={publishes}）"),
    );

    // 真實並行：兩個執行緒同時 push 各自依同一 head 計畫好的 commit
    commit_file(
        ctx,
        &ra,
        "A",
        "src/t02-race.txt",
        &text("alpha real race"),
        "feat: t02 race",
    )?;
    expected_commits += 1;
    commit_file(
        ctx,
        &rb2,
        "B",
        "beta3.txt",
        &text("project beta 3"),
        "feat: beta 3",
    )?;
    let pa = match plan_push(ctx, &mut a, &ra, &p1)? {
        Planned::Ready(p) => p,
        Planned::Stop(o) => return Err(format!("A 計畫非預期: {o:?}")),
    };
    let pb = match plan_push(ctx, &mut b, &rb2, &p2)? {
        Planned::Ready(p) => p,
        Planned::Stop(o) => return Err(format!("B 計畫非預期: {o:?}")),
    };
    let barrier = Barrier::new(2);
    let (res_a, res_b) = std::thread::scope(|s| {
        let h1 = s.spawn(|| {
            barrier.wait();
            try_publish(ctx, &a.mirror, "A", &a.storage_url, &pa.commit)
        });
        let h2 = s.spawn(|| {
            barrier.wait();
            try_publish(ctx, &b.mirror, "B", &b.storage_url, &pb.commit)
        });
        (h1.join().unwrap(), h2.join().unwrap())
    });
    let exactly_one = res_a.is_ok() != res_b.is_ok();
    let loser_msg = res_a
        .as_ref()
        .err()
        .or(res_b.as_ref().err())
        .cloned()
        .unwrap_or_default();
    rep.ck(
        "T02",
        "真實同時 push：恰一方成功、另一方被拒",
        exactly_one,
        format!(
            "A={} B={} 敗方訊息=\"{}\"",
            res_a.is_ok(),
            res_b.is_ok(),
            loser_msg
                .lines()
                .find(|l| l.contains("rejected") || l.contains("error"))
                .unwrap_or("")
                .trim()
                .replace('\t', " ")
        ),
    );
    if !exactly_one {
        return Err("並行 push 結果非預期，中止後續情境".into());
    }
    let retry = if res_a.is_ok() {
        confirm_publish(ctx, &mut a, &ra, &p1, &pa)?;
        push(ctx, &mut b, &rb2, &p2, None)?
    } else {
        confirm_publish(ctx, &mut b, &rb2, &p2, &pb)?;
        push(ctx, &mut a, &ra, &p1, None)?
    };
    gen1 += 1;
    publishes += 2;
    let (ok, d) = both_manifests(&a, gen1, 2)?;
    rep.ck(
        "T02",
        "敗方重新計畫後成功；兩專案 manifest 均未遺失",
        matches!(retry.outcome, PushOutcome::Published { .. })
            && ok
            && count(
                ctx,
                &storage,
                "check",
                &["rev-list", "--count", STORAGE_BRANCH],
            )? == publishes,
        format!(
            "敗方重試={:?}；{d}（預期 commit 數={publishes}）",
            retry.outcome
        ),
    );
    let o = pull(ctx, &mut b, &rb, &p1)?;
    rep.ck(
        "T02",
        "並行後專案一 B Pull 正常",
        matches!(o, PullOutcome::FastForwarded { .. }),
        format!("{o:?}").chars().take(90).collect::<String>(),
    );
    check_same(
        ctx,
        rep,
        "T02",
        "並行後專案一 A／B 一致",
        &ra,
        "A",
        &rb,
        "B",
    )?;

    // ═════════ T01 兩裝置同時 Push 同一分支（兼 G04 diverged）═════════
    rep.say("\n== T01 兩裝置同時 Push 同一分支（兼 G04 diverged）==");
    let a_commit = commit_file(
        ctx,
        &ra,
        "A",
        "src/t01-a.txt",
        &text("A side of the race"),
        "feat: t01 from A",
    )?;
    let b_commit = commit_file(
        ctx,
        &rb,
        "B",
        "src/t01-b.txt",
        &text("B side of the race"),
        "feat: t01 from B",
    )?;
    let a_before = snap(ctx, &ra, "A")?;
    let mut hook_res: Option<PushReport> = None;
    let ar = {
        let mut hook = || -> Res<()> {
            hook_res = Some(push(ctx, &mut b, &rb, &p1, None)?);
            Ok(())
        };
        push(ctx, &mut a, &ra, &p1, Some(&mut hook))?
    };
    let br = hook_res.ok_or("hook 未執行")?;
    gen1 += 1;
    publishes += 1;
    let a_after = snap(ctx, &ra, "A")?;
    rep.ck(
        "T01",
        "B 成功；A 被拒 → 重新 fetch → 判定分歧 → 安全拒絕",
        matches!(br.outcome, PushOutcome::Published { .. })
            && ar.outcome == PushOutcome::RefusedDiverged(1, 1)
            && ar.attempts == 2
            && ar.rejections.len() == 1,
        format!(
            "B={:?} A={:?} A嘗試次數={} 拒絕訊息=\"{}\"",
            br.outcome,
            ar.outcome,
            ar.attempts,
            first_reject_line(&ar)
        ),
    );
    let h = storage_fetch(ctx, &a)?.ok_or("no head")?;
    let (mt, _) = read_manifest(ctx, &a, &p1, &h)?.ok_or("no manifest")?;
    let a_lost_commit = ar
        .plan
        .as_ref()
        .map(|p| p.commit.clone())
        .unwrap_or_default();
    let orphan_in_remote = ctx
        .git(&storage, "check", &["cat-file", "-e", &a_lost_commit])
        .ok();
    rep.ck(
        "T01",
        "storage 只前進一代、指向 B 的 commit；A 被拒的發布未進入遠端",
        mt.generation == gen1
            && mt.target_refs.get("refs/heads/main") == Some(&b_commit)
            && count(ctx, &storage, "check", &["rev-list", "--count", STORAGE_BRANCH])? == publishes
            && !orphan_in_remote,
        format!("manifest gen={} target={} (B={})；storage commit 數={publishes}；A 被拒 commit {} 存在於遠端={orphan_in_remote}", mt.generation, s8(mt.target_refs.get("refs/heads/main").map(|s| s.as_str()).unwrap_or("?")), s8(&b_commit), s8(&a_lost_commit)),
    );
    rep.ck(
        "T01",
        "A 的分支、工作區、index 未被改動",
        same_workspace(&a_before, &a_after) && a_after.branch == a_commit,
        format!(
            "main 仍為 {}；HEAD／tree／status／檔案雜湊前後相同={}",
            s8(&a_after.branch),
            same_workspace(&a_before, &a_after)
        ),
    );
    let sa = status(ctx, &mut a, &ra, &p1)?;
    let po = pull(ctx, &mut a, &ra, &p1)?;
    let a_after_pull = snap(ctx, &ra, "A")?;
    let aref = rev_parse_opt(ctx, &ra, "A", "refs/remotes/amagi/main").unwrap_or_default();
    rep.ck(
        "G04",
        "diverged：Pull 只 fetch 到隔離 ref、不自動合併、不覆蓋",
        sa == Some(Relation::Diverged(1, 1))
            && po == PullOutcome::RefusedDiverged(1, 1)
            && same_workspace(&a_before, &a_after_pull)
            && aref == b_commit,
        format!(
            "A={sa:?} pull={po:?} refs/remotes/amagi/main={}（B 的 commit）工作區不變={}",
            s8(&aref),
            same_workspace(&a_before, &a_after_pull)
        ),
    );
    // 使用者自行以原生 Git／SourceTree 手動合併後，才能再次 Push
    user_git(
        ctx,
        &ra,
        "A",
        &["merge", "-q", "--no-edit", "refs/remotes/amagi/main"],
    )?;
    expected_commits += 3; // A 的 commit、B 的 commit、手動 merge commit
    let sa = status(ctx, &mut a, &ra, &p1)?;
    let r = push(ctx, &mut a, &ra, &p1, None)?;
    gen1 += 1;
    publishes += 1;
    let o = pull(ctx, &mut b, &rb, &p1)?;
    rep.ck(
        "T01",
        "使用者手動 merge 後：A 轉為 ahead 並可 Push，B fast-forward",
        sa == Some(Relation::Ahead(2))
            && r.outcome
                == PushOutcome::Published {
                    generation: gen1,
                    kind: "incremental".into(),
                }
            && matches!(o, PullOutcome::FastForwarded { .. }),
        format!(
            "A={sa:?} push={:?} prerequisites={:?}",
            r.outcome,
            r.plan.as_ref().map(|p| p
                .prerequisites
                .iter()
                .map(|x| s8(x).to_string())
                .collect::<Vec<_>>())
        ),
    );
    check_same(
        ctx,
        rep,
        "T01",
        "手動合併並同步後 A／B 一致",
        &ra,
        "A",
        &rb,
        "B",
    )?;
    let total = count(ctx, &ra, "A", &["rev-list", "--count", "refs/heads/main"])?;
    rep.ck(
        "T01",
        "最終 commit 數符合預期（唯一的 merge commit 為使用者手動建立）",
        total == expected_commits
            && count(
                ctx,
                &ra,
                "A",
                &["rev-list", "--merges", "--count", "refs/heads/main"],
            )? == 1,
        format!("commit 數={total} 預期={expected_commits}"),
    );

    // ═════════ G04 unrelated ═════════
    rep.say("\n== G04 unrelated（無共同歷史）==");
    let ru = root.join("device U").join("unrelated-alpha");
    init_repo(ctx, &ru, "U")?;
    commit_file(
        ctx,
        &ru,
        "U",
        "other.txt",
        &text("unrelated history 1"),
        "init: unrelated",
    )?;
    commit_file(
        ctx,
        &ru,
        "U",
        "other2.txt",
        &text("unrelated history 2"),
        "feat: unrelated 2",
    )?;
    let u_before = snap(ctx, &ru, "U")?;
    let su = status(ctx, &mut u, &ru, &p1)?;
    let pu = push(ctx, &mut u, &ru, &p1, None)?;
    let lu = pull(ctx, &mut u, &ru, &p1)?;
    let u_after = snap(ctx, &ru, "U")?;
    rep.ck(
        "G04",
        "unrelated：Push 與 Pull 皆拒絕，本機不被覆蓋",
        su == Some(Relation::Unrelated)
            && pu.outcome == PushOutcome::RefusedUnrelated
            && lu == PullOutcome::RefusedUnrelated
            && same_workspace(&u_before, &u_after),
        format!(
            "U={su:?} push={:?} pull={lu:?} 工作區不變={}",
            pu.outcome,
            same_workspace(&u_before, &u_after)
        ),
    );

    // ═════════ G01 補強：全新裝置由完整 + 全部增量鏈重建 ═════════
    rep.say("\n== G01 補強：全新裝置由完整 bundle + 全部增量鏈重建 ==");
    let mut bf = b.fork_with_mirror(ctx, "fresh", &url, false)?;
    let rbf = root.join("device B").join("fresh-restore");
    init_repo(ctx, &rbf, "B")?;
    let o = pull(ctx, &mut bf, &rbf, &p1)?;
    let hfin = storage_fetch(ctx, &a)?.ok_or("no head")?;
    let (mfin, _) = read_manifest(ctx, &a, &p1, &hfin)?.ok_or("no manifest")?;
    rep.ck(
        "G01",
        "空目錄由整條物件鏈還原",
        matches!(o, PullOutcome::Initialized(_)),
        format!(
            "manifest gen={} 物件鏈長度={}（1 完整 + {} 增量）",
            mfin.generation,
            mfin.objects.len(),
            mfin.objects.len() - 1
        ),
    );
    check_same(
        ctx,
        rep,
        "G01",
        "A 與全新還原：commit／tree／refs／fsck",
        &ra,
        "A",
        &rbf,
        "B",
    )?;
    rep.ck(
        "G01",
        "全新還原的工作區檔案雜湊與 A 一致",
        wt_hash(&ra) == wt_hash(&rbf),
        format!("wt={}", s8(&wt_hash(&rbf))),
    );

    // ═════════ R1 曾信任的共享狀態消失（審查 r1 必要修正）═════════
    rep.say("\n== R1 曾信任的 manifest／storage 分支消失（審查 r1 必要修正）==");
    commit_file(
        ctx,
        &ra,
        "A",
        "src/r1.txt",
        &text("published before the trusted state vanishes"),
        "feat: r1",
    )?;
    let r = push(ctx, &mut a, &ra, &p1, None)?;
    gen1 += 1;
    publishes += 1;
    // B 只做 Status（fetch）：已驗證最新 generation，但工作分支仍停在前一版
    let sb = status(ctx, &mut b, &rb, &p1)?;
    let b_before = snap(ctx, &rb, "B")?;
    let b_trusted_gen = b.last_trusted.get(&p1.id).map(|t| t.0);
    rep.ck(
        "R1",
        "前置：B 已信任最新 generation，分支落後一版",
        matches!(r.outcome, PushOutcome::Published { .. })
            && sb == Some(Relation::Behind(1))
            && b_trusted_gen == Some(gen1),
        format!(
            "A push={:?}；B={sb:?}；B 可信 generation={b_trusted_gen:?}",
            r.outcome
        ),
    );
    for (case, desc) in [
        ("manifest-deleted", "manifest 被刪、密文物件保留"),
        ("branch-missing", "storage 分支消失"),
    ] {
        for (variant, keep, vdesc) in [
            ("mem", true, "記憶體可信狀態仍在"),
            ("restart", false, "模擬重啟：僅剩既有 amagi ref"),
        ] {
            let dir = storage_copy(ctx, &url, &format!("r1-{case}-{variant}"))?;
            let mut setup_ok = true;
            if case == "manifest-deleted" {
                drop_path_commit(ctx, &dir, &p1.manifest_path())?;
                let names = ctx.git_ok(
                    &dir,
                    "check",
                    &["ls-tree", "-r", "--name-only", STORAGE_BRANCH],
                )?;
                let objs = names
                    .lines()
                    .filter(|l| l.starts_with(&format!("projects/{}/objects/", p1.id)))
                    .count() as u64;
                setup_ok = objs == gen1 && !names.lines().any(|l| l == p1.manifest_path());
            } else {
                ctx.git_ok(&dir, "attacker", &["update-ref", "-d", STORAGE_BRANCH])?;
            }
            let head_before = rev_parse_opt(ctx, &dir, "check", STORAGE_BRANCH);
            let mut v =
                b.fork_with_mirror(ctx, &format!("r1-{case}-{variant}"), &url_of(&dir), keep)?;
            let t0 = v.last_trusted.clone();
            let st = status(ctx, &mut v, &rb, &p1);
            let pl = pull(ctx, &mut v, &rb, &p1);
            let pu = push(ctx, &mut v, &rb, &p1, None).map(|r| r.outcome);
            let head_after = rev_parse_opt(ctx, &dir, "check", STORAGE_BRANCH);
            let after = snap(ctx, &rb, "B")?;
            let leftovers = std::fs::read_dir(&v.tmp).map(|d| d.count()).unwrap_or(0);
            let refused = |e: Option<&String>| {
                e.map(|m| m.contains(TRUSTED_STATE_MISSING))
                    .unwrap_or(false)
            };
            let all_refused = refused(st.as_ref().err())
                && refused(pl.as_ref().err())
                && refused(pu.as_ref().err());
            let show = |s: String| s.chars().take(70).collect::<String>();
            rep.ck(
                "R1",
                &format!("{desc}（{vdesc}）→ Status／Pull／Push 皆於計畫前拒絕，storage 與本機不變"),
                setup_ok
                    && all_refused
                    && head_before == head_after
                    && v.last_trusted == t0
                    && b_before == after
                    && leftovers == 0,
                format!(
                    "status={} | pull={} | push={} | storage HEAD {:?}→{:?} 不變={} | 可信狀態不變={} | B 快照相同={} | 殘留暫存={leftovers}",
                    show(format!("{st:?}")),
                    show(format!("{pl:?}")),
                    show(format!("{pu:?}")),
                    head_before.as_deref().map(s8),
                    head_after.as_deref().map(s8),
                    head_before == head_after,
                    v.last_trusted == t0,
                    b_before == after
                ),
            );
        }
    }
    let o = pull(ctx, &mut b, &rb, &p1)?;
    rep.ck(
        "R1",
        "對照組：真正的 storage 未受影響，B 正常 Pull",
        matches!(o, PullOutcome::FastForwarded { .. }),
        format!("{o:?}").chars().take(90).collect::<String>(),
    );
    check_same(
        ctx,
        rep,
        "R1",
        "對照組 Pull 後 A／B 一致",
        &ra,
        "A",
        &rb,
        "B",
    )?;

    // ═════════ 附帶檢查（非本次指定驗收項）═════════
    rep.say("\n== 附帶檢查（S05／S07 僅 POC 層級、非完整驗收）==");
    let objs = ctx.git_ok(&storage, "check", &["rev-list", "--all", "--objects"])?;
    let (mut blobs, mut bad_path, mut bad_blob) = (0, vec![], vec![]);
    let needles: [&[u8]; 6] = [
        MARKER.as_bytes(),
        b"synthetic-alpha",
        b"synthetic-beta",
        b"refs/heads",
        b"AGE-SECRET-KEY",
        b"git bundle",
    ];
    for line in objs.lines() {
        let Some((sha, path)) = line.split_once(' ') else {
            continue;
        };
        if ctx.git(&storage, "check", &["cat-file", "-t", sha]).text() != "blob" {
            continue;
        }
        blobs += 1;
        if !allowed_storage_path(path) {
            bad_path.push(path.to_string());
        }
        let data = ctx
            .git(&storage, "check", &["cat-file", "blob", sha])
            .stdout;
        let leaked = needles
            .iter()
            .any(|n| data.windows(n.len()).any(|w| w == *n));
        if !data.starts_with(b"age-encryption.org/v1\n") || leaked {
            bad_blob.push(path.to_string());
        }
    }
    let subjects = ctx.git_ok(
        &storage,
        "check",
        &["log", "--format=%an <%ae> %s", STORAGE_BRANCH],
    )?;
    let generic = subjects
        .lines()
        .all(|l| l == format!("amagi-poc <poc@amagi.invalid> {STORAGE_MSG}"));
    rep.ck(
        "S05*",
        "storage 全歷史：路徑皆在 allowlist、blob 皆為 age 密文且無明文標記、commit 訊息通用",
        bad_path.is_empty() && bad_blob.is_empty() && generic && blobs > 0,
        format!("掃描 blob={blobs} 違規路徑={bad_path:?} 可疑 blob={bad_blob:?} commit 訊息皆通用={generic}"),
    );
    let n = count(
        ctx,
        &storage,
        "check",
        &["rev-list", "--count", STORAGE_BRANCH],
    )?;
    rep.ck(
        "FSCK",
        "storage remote fsck 通過，commit 數等於成功發布次數",
        fsck(ctx, &storage, "check") && n == publishes,
        format!("git fsck --full --strict；storage commit 數={n} 成功發布={publishes}"),
    );
    let left = tmp_leftovers(ctx);
    rep.ck(
        "S07*",
        "流程結束後無殘留明文暫存檔",
        left.is_empty(),
        format!("殘留={left:?}"),
    );
    Ok(())
}

/// 檢查一次增量發布：種類、generation、prerequisites、只含必要物件。
fn incr_check(
    ctx: &Ctx,
    rep: &mut Rep,
    label: &str,
    repo: &Path,
    who: &str,
    r: &PushReport,
    gen: u64,
    full_objs: u64,
) -> Res<()> {
    let p = r.plan.clone().ok_or("no plan")?;
    let base = p.base.clone().unwrap_or_default();
    let need = count(
        ctx,
        repo,
        who,
        &[
            "rev-list",
            "--objects",
            "--count",
            &format!("{base}..{}", p.local_sha),
        ],
    )?;
    let all = count(
        ctx,
        repo,
        who,
        &["rev-list", "--objects", "--count", &p.local_sha],
    )?;
    rep.ck(
        "G02",
        &format!("{label}：增量 bundle 只含必要物件"),
        r.outcome == PushOutcome::Published { generation: gen, kind: "incremental".into() }
            && p.prerequisites == vec![base.clone()]
            && p.pack_objects as u64 == need
            && need < all
            && all >= full_objs,
        format!("gen={gen} base={} prerequisites={:?} bundle={}B pack物件={}（BASE..ref 必要={need}，全歷史={all}）", s8(&base), p.prerequisites.iter().map(|x| s8(x)).collect::<Vec<_>>(), p.bundle_len, p.pack_objects),
    );
    Ok(())
}

fn main() {
    let poc_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    // 證據檔以 run 編號命名，重跑不會覆寫先前的證據
    let run_id = format!("run-{stamp}-{}", std::process::id());
    let root = poc_dir.join("work").join(&run_id);
    let evidence = poc_dir.join("evidence");
    std::fs::create_dir_all(&root).expect("建立 work 目錄");
    std::fs::create_dir_all(&evidence).expect("建立 evidence 目錄");
    let git_exe = std::env::var("AMAGI_POC_GIT").unwrap_or_else(|_| "git".into());
    let ctx = Ctx::new(
        git_exe.clone(),
        root.clone(),
        &evidence.join(format!("{run_id}-run.log")),
    )
    .expect("初始化");
    let mut rep = Rep {
        rows: vec![],
        lines: vec![],
    };

    rep.say("Amagi Sync M0 POC — 隔離技術可行性驗證");
    rep.say(format!(
        "git 執行檔: {git_exe} → {}",
        ctx.git(&root, "setup", &["--version"]).text()
    ));
    rep.say(
        "加密: age crate 0.12.1（X25519 recipients）；簽章: ed25519-dalek 2.x（verify_strict）",
    );
    rep.say(format!("隔離工作目錄: {}", root.display()));
    rep.say("資料: 全部為程式產生的合成 repo 與測試金鑰；storage remote 為本機 bare repo；無任何網路連線");

    let result = run(&ctx, &mut rep);
    if let Err(e) = &result {
        rep.ck("ABORT", "情境中止（其後項目未執行）", false, e.clone());
    }

    rep.say("\n== 彙總 ==");
    let mut by: BTreeMap<String, (u32, u32)> = BTreeMap::new();
    for (id, _, pass, _) in &rep.rows {
        let e = by.entry(id.clone()).or_default();
        if *pass {
            e.0 += 1;
        } else {
            e.1 += 1;
        }
    }
    let summary: Vec<String> = by
        .iter()
        .map(|(id, (p, f))| {
            format!(
                "  {id:<6} {}  （通過 {p}／失敗 {f}）",
                if *f == 0 { "PASS" } else { "FAIL" }
            )
        })
        .collect();
    for l in summary {
        rep.say(l);
    }
    let failed = rep.rows.iter().filter(|r| !r.2).count();
    rep.say(format!(
        "檢查點總數 {}，失敗 {}，git 呼叫 {} 次；完整指令與輸出見 poc/evidence/{run_id}-run.log",
        rep.rows.len(),
        failed,
        ctx.git_calls.load(std::sync::atomic::Ordering::SeqCst)
    ));
    let _ = std::fs::write(
        evidence.join(format!("{run_id}-summary.txt")),
        rep.lines.join("\n") + "\n",
    );
    // 指標檔：只記最近一次執行的編號與結果，本身不是證據
    let _ = std::fs::write(
        evidence.join("LATEST.txt"),
        format!("{run_id}\n檢查點 {}，失敗 {}\n", rep.rows.len(), failed),
    );
    std::process::exit(if failed == 0 { 0 } else { 1 });
}
