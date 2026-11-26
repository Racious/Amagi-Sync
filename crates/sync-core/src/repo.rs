//! 專案 repo（使用者的 Git 工作區）上的操作。
//!
//! - 只寫入 `refs/remotes/amagi/<branch>`、`refs/amagi/safety/<branch>`、一次性 `refs/amagi/incoming/*`；
//!   Pull 時在條件成立下 `merge --ff-only`。不讀寫 origin／upstream／config。
//! - 每次呼叫加 `core.fsmonitor=false`、停用自動 gc／maintenance；預設以空 hooks 目錄停用使用者 hook（A1）。

use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};

use amagi_git_adapter::{is_full_sha1, Git, GitOutput};

use crate::{Res, SyncError};

/// 本機分支相對於已發布版本的關係。不以日期判斷。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Relation {
    Equal,
    Ahead(u64),
    Behind(u64),
    Diverged(u64, u64),
    Unrelated,
}

/// 前置檢查結果。`unsupported` 非空時一律不得 Push／Pull（G09、G10）。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Preflight {
    pub unsupported: Vec<String>,
    /// 有未提交（staged／unstaged／untracked）變更（G05）
    pub dirty: bool,
    /// 目前 checkout 的是選定分支
    pub on_branch: bool,
    /// 選定分支的 commit；尚未誕生為 None
    pub local: Option<String>,
}

/// bundle 標頭（只讀到第一個空行，不讀 pack）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BundleHeader {
    pub prerequisites: Vec<String>,
    pub refs: Vec<(String, String)>,
}

const MAX_BUNDLE_HEADER: u64 = 1024 * 1024;

pub struct ProjectRepo {
    git: Git,
    path: PathBuf,
    hooks_arg: Option<String>,
}

impl ProjectRepo {
    /// `no_hooks_dir` 為 Some 時以該空目錄取代 hooks 目錄（不執行使用者 hook）。
    pub fn new(git: Git, path: &Path, no_hooks_dir: Option<&Path>) -> ProjectRepo {
        ProjectRepo {
            git,
            path: path.to_path_buf(),
            hooks_arg: no_hooks_dir.map(|d| format!("core.hooksPath={}", d.display())),
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub(crate) fn set_path(&mut self, path: &Path) {
        self.path = path.to_path_buf();
    }

    pub(crate) fn git(&self) -> &Git {
        &self.git
    }

    fn full_args<'a>(&'a self, rest: &[&'a str]) -> Vec<&'a str> {
        let mut v = vec![
            "-c",
            "core.fsmonitor=false",
            "-c",
            "gc.auto=0",
            "-c",
            "maintenance.auto=false",
        ];
        if let Some(h) = &self.hooks_arg {
            v.extend(["-c", h.as_str()]);
        }
        v.extend_from_slice(rest);
        v
    }

    pub fn run(&self, rest: &[&str]) -> Res<GitOutput> {
        Ok(self.git.run(&self.path, &self.full_args(rest))?)
    }

    pub fn ok(&self, rest: &[&str]) -> Res<String> {
        Ok(self.git.run_ok(&self.path, &self.full_args(rest))?)
    }

    /// 解析為 commit；不存在回傳 None。
    pub fn rev_opt(&self, rev: &str) -> Res<Option<String>> {
        let spec = format!("{rev}^{{commit}}");
        let o = self.run(&["rev-parse", "--verify", "-q", &spec])?;
        if !o.success() {
            return Ok(None);
        }
        let sha = o.text();
        if !is_full_sha1(&sha) {
            return Err(SyncError::Unexpected(format!(
                "rev-parse 輸出異常：{sha:?}"
            )));
        }
        Ok(Some(sha))
    }

    pub fn commit_exists(&self, sha: &str) -> Res<bool> {
        Ok(self
            .run(&["cat-file", "-e", &format!("{sha}^{{commit}}")])?
            .success())
    }

    pub fn is_ancestor(&self, a: &str, b: &str) -> Res<bool> {
        let o = self.run(&["merge-base", "--is-ancestor", a, b])?;
        match o.code {
            0 => Ok(true),
            1 => Ok(false),
            _ => Err(SyncError::Unexpected(format!(
                "merge-base --is-ancestor 失敗：{}",
                o.stderr.trim()
            ))),
        }
    }

    /// 以 merge-base 與 rev-list --left-right --count 判定，並以 is-ancestor 交叉檢查（D06）。
    pub fn classify(&self, local: &str, remote: &str) -> Res<Relation> {
        if local == remote {
            return Ok(Relation::Equal);
        }
        let mb = self.run(&["merge-base", local, remote])?;
        match mb.code {
            0 => {}
            1 => return Ok(Relation::Unrelated),
            _ => {
                return Err(SyncError::Unexpected(format!(
                    "merge-base 失敗：{}",
                    mb.stderr.trim()
                )))
            }
        }
        let range = format!("{local}...{remote}");
        let out = self.ok(&["rev-list", "--left-right", "--count", &range])?;
        let nums: Vec<u64> = out
            .split_whitespace()
            .filter_map(|x| x.parse().ok())
            .collect();
        let rel = match nums.as_slice() {
            [0, 0] => Relation::Equal,
            [a, 0] => Relation::Ahead(*a),
            [0, b] => Relation::Behind(*b),
            [a, b] => Relation::Diverged(*a, *b),
            _ => {
                return Err(SyncError::Unexpected(format!(
                    "rev-list 輸出無法解析：{out}"
                )))
            }
        };
        let remote_in_local = self.is_ancestor(remote, local)?;
        let local_in_remote = self.is_ancestor(local, remote)?;
        let consistent = match rel {
            Relation::Ahead(_) => remote_in_local && !local_in_remote,
            Relation::Behind(_) => local_in_remote && !remote_in_local,
            Relation::Diverged(..) => !local_in_remote && !remote_in_local,
            _ => true,
        };
        if !consistent {
            return Err(SyncError::Unexpected("狀態判定交叉檢查不一致".into()));
        }
        Ok(rel)
    }

    /// 帶 old 值的 compare-and-swap 更新 ref；`old` 為 None 表示必須原本不存在。
    pub fn update_ref_cas(&self, name: &str, new: &str, old: Option<&str>) -> Res<()> {
        let zero = "0".repeat(40);
        self.ok(&["update-ref", name, new, old.unwrap_or(&zero)])?;
        Ok(())
    }

    pub fn delete_ref(&self, name: &str) -> Res<()> {
        self.ok(&["update-ref", "-d", name])?;
        Ok(())
    }

    /// 刪除崩潰後可能殘留的一次性 ref。
    pub fn cleanup_incoming(&self) -> Res<usize> {
        let refs = self.ok(&[
            "for-each-ref",
            "--format=%(refname)",
            "refs/amagi/incoming/",
        ])?;
        let mut n = 0;
        for r in refs.lines().filter(|l| !l.is_empty()) {
            self.delete_ref(r)?;
            n += 1;
        }
        Ok(n)
    }

    fn git_path_exists(&self, name: &str) -> Res<bool> {
        let p = self.ok(&["rev-parse", "--git-path", name])?;
        let p = PathBuf::from(p);
        let full = if p.is_absolute() {
            p
        } else {
            self.path.join(p)
        };
        Ok(full.exists())
    }

    /// 前置檢查（G05、G09、G10、object format）。
    pub fn preflight(&self, branch: &str) -> Res<Preflight> {
        let mut pf = Preflight::default();
        let inside = self.run(&["rev-parse", "--is-inside-work-tree"])?;
        if !inside.success() || inside.text() != "true" {
            pf.unsupported.push("不是 Git 工作目錄".into());
            return Ok(pf);
        }
        let top = self.ok(&["rev-parse", "--show-toplevel"])?;
        let same = match (
            std::fs::canonicalize(&top),
            std::fs::canonicalize(&self.path),
        ) {
            (Ok(a), Ok(b)) => a == b,
            _ => false,
        };
        if !same {
            pf.unsupported.push("登記的路徑不是 repo 根目錄".into());
        }
        if self.ok(&["rev-parse", "--is-shallow-repository"])? != "false" {
            pf.unsupported.push("shallow clone 不支援".into());
        }
        if self.ok(&["rev-parse", "--show-object-format"])? != "sha1" {
            pf.unsupported.push("只支援 SHA-1 repo".into());
        }
        if self
            .run(&["config", "--get", "extensions.partialClone"])?
            .success()
        {
            pf.unsupported.push("partial clone 不支援".into());
        }
        for (name, what) in [
            ("MERGE_HEAD", "merge 進行中"),
            ("CHERRY_PICK_HEAD", "cherry-pick 進行中"),
            ("REVERT_HEAD", "revert 進行中"),
            ("rebase-merge", "rebase 進行中"),
            ("rebase-apply", "rebase 或 am 進行中"),
            ("BISECT_LOG", "bisect 進行中"),
        ] {
            if self.git_path_exists(name)? {
                pf.unsupported.push(what.into());
            }
        }
        let bref = format!("refs/heads/{branch}");
        pf.local = self.rev_opt(&bref)?;
        if let Some(tip) = &pf.local {
            let tree = self.run(&["ls-tree", "-r", "-z", "--full-tree", tip])?;
            if !tree.success() {
                return Err(SyncError::Unexpected("無法列出分支內容".into()));
            }
            for rec in tree.stdout.split(|b| *b == 0).filter(|r| !r.is_empty()) {
                let rec = String::from_utf8_lossy(rec);
                let Some((meta, path)) = rec.split_once('\t') else {
                    continue;
                };
                if meta.starts_with("160000 ") {
                    pf.unsupported.push(format!("含 submodule：{path}"));
                } else if path == ".gitattributes" || path.ends_with("/.gitattributes") {
                    let spec = format!("{tip}:{path}");
                    let blob = self.run(&["cat-file", "blob", &spec])?;
                    if String::from_utf8_lossy(&blob.stdout).contains("filter=lfs") {
                        pf.unsupported.push(format!("使用 Git LFS：{path}"));
                    }
                }
            }
        }
        let status = self.run(&[
            "status",
            "--porcelain=v1",
            "-z",
            "--untracked-files=normal",
            "--ignore-submodules=none",
        ])?;
        if !status.success() {
            return Err(SyncError::Unexpected("git status 失敗".into()));
        }
        pf.dirty = !status.stdout.is_empty();
        let head = self.run(&["symbolic-ref", "-q", "HEAD"])?;
        pf.on_branch = head.success() && head.text() == bref;
        Ok(pf)
    }
}

/// 讀 bundle 標頭；只接受 v2（SHA-1）。
pub fn read_bundle_header(path: &Path) -> Res<BundleHeader> {
    let f = std::fs::File::open(path).map_err(|e| SyncError::Io(e.to_string()))?;
    let mut r = BufReader::new(f.take(MAX_BUNDLE_HEADER));
    let mut line = String::new();
    let mut first = true;
    let mut hdr = BundleHeader {
        prerequisites: vec![],
        refs: vec![],
    };
    loop {
        line.clear();
        let n = r
            .read_line(&mut line)
            .map_err(|_| SyncError::BundleMismatch("bundle 標頭無法讀取".into()))?;
        if n == 0 {
            return Err(SyncError::BundleMismatch("bundle 標頭不完整".into()));
        }
        let l = line.trim_end_matches('\n');
        if first {
            if l != "# v2 git bundle" {
                return Err(SyncError::BundleMismatch("只接受 v2 git bundle".into()));
            }
            first = false;
            continue;
        }
        if l.is_empty() {
            return Ok(hdr);
        }
        if let Some(rest) = l.strip_prefix('-') {
            let sha = rest.split(' ').next().unwrap_or("");
            if !is_full_sha1(sha) {
                return Err(SyncError::BundleMismatch("prerequisite 格式錯誤".into()));
            }
            hdr.prerequisites.push(sha.to_string());
        } else {
            let (sha, name) = l
                .split_once(' ')
                .ok_or_else(|| SyncError::BundleMismatch("bundle ref 行格式錯誤".into()))?;
            if !is_full_sha1(sha) {
                return Err(SyncError::BundleMismatch("bundle ref SHA 格式錯誤".into()));
            }
            hdr.refs.push((sha.to_string(), name.to_string()));
        }
    }
}
