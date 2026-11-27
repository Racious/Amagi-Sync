//! 雙裝置測試環境：一個本機 bare storage 遠端、每台裝置各自的 journal、鏡像、專案 repo、暫存目錄。
//! 全部為合成資料與執行時產生的測試金鑰。

#![allow(dead_code)]

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use amagi_crypto::{DeviceSecret, ManifestPayload};
use amagi_git_adapter::{ConfigPolicy, Git, GitExe, RunOpts};
use amagi_journal::Journal;
use amagi_storage_git::{GitStorage, StoragePath, StorageProvider};
use amagi_sync_core::{Engine, EngineConfig, TrustSet, DEFAULT_MAX_BUNDLE_BYTES};

pub const S: &str = "aaaaaaaa-0000-4000-8000-000000000001";
pub const P1: &str = "11111111-1111-4111-8111-111111111111";
pub const P2: &str = "22222222-2222-4222-8222-222222222222";

pub struct Dev {
    pub name: String,
    pub secret: DeviceSecret,
    pub dir: PathBuf,
}

impl Dev {
    pub fn db(&self) -> PathBuf {
        self.dir.join("amagi.db")
    }
    pub fn mirror(&self) -> PathBuf {
        self.dir.join("mirror.git")
    }
    pub fn tmp(&self) -> PathBuf {
        self.dir.join("tmp")
    }
    pub fn repo(&self, project: &str) -> PathBuf {
        self.dir.join(format!("repo-{}", &project[..4]))
    }
}

pub struct World {
    _tmp: tempfile::TempDir,
    pub root: PathBuf,
    pub remote: PathBuf,
    empty: PathBuf,
    pub no_hooks: PathBuf,
    pub trust: TrustSet,
}

pub const IDENT: [(&str, &str); 4] = [
    ("GIT_AUTHOR_NAME", "amagi-test"),
    ("GIT_AUTHOR_EMAIL", "test@amagi.invalid"),
    ("GIT_COMMITTER_NAME", "amagi-test"),
    ("GIT_COMMITTER_EMAIL", "test@amagi.invalid"),
];

impl World {
    pub fn new() -> World {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().to_path_buf();
        let empty = root.join("empty.gitconfig");
        std::fs::write(&empty, b"").unwrap();
        let no_hooks = root.join("no-hooks");
        std::fs::create_dir(&no_hooks).unwrap();
        let remote = root.join("storage-remote.git");
        let w = World {
            _tmp: tmp,
            root,
            remote,
            empty,
            no_hooks,
            trust: TrustSet::default(),
        };
        w.git()
            .run_ok(
                &w.root,
                &[
                    "init",
                    "--bare",
                    "-q",
                    "-b",
                    "main",
                    w.remote.to_str().unwrap(),
                ],
            )
            .unwrap();
        w
    }

    pub fn git(&self) -> Git {
        Git::new(
            GitExe::discover().unwrap(),
            ConfigPolicy::Isolated {
                empty_config: self.empty.clone(),
            },
        )
    }

    pub fn url(&self) -> String {
        self.remote.to_str().unwrap().replace('\\', "/")
    }

    /// 建立裝置，並在其 journal 登記 storage 與專案（repo 路徑尚未建立）。
    pub fn device(&self, name: &str, projects: &[&str]) -> Dev {
        let dir = self.root.join(format!("dev-{name}"));
        std::fs::create_dir_all(dir.join("tmp")).unwrap();
        let dev = Dev {
            name: name.into(),
            secret: DeviceSecret::generate(),
            dir,
        };
        let mut j = Journal::open(&dev.db()).unwrap();
        j.add_storage(S, &self.url(), &dev.mirror()).unwrap();
        for p in projects {
            j.add_project(p, S, &dev.repo(p), &["main"]).unwrap();
        }
        dev
    }

    pub fn set_trust(&mut self, devs: &[&Dev]) {
        self.trust = TrustSet::new(devs.iter().map(|d| d.secret.public())).unwrap();
    }

    pub fn cfg(&self, dev: &Dev) -> EngineConfig {
        EngineConfig {
            tmp_dir: dev.tmp(),
            no_hooks_dir: self.no_hooks.clone(),
            run_user_hooks: false,
            max_bundle_bytes: DEFAULT_MAX_BUNDLE_BYTES,
        }
    }

    pub fn storage(&self, dev: &Dev) -> GitStorage {
        GitStorage::open(self.git(), &dev.mirror(), &self.url()).unwrap()
    }

    /// 每次重新開啟 journal 與 storage（等同重新啟動程式）。
    pub fn run<R>(
        &self,
        dev: &Dev,
        project: &str,
        f: impl FnOnce(&mut Engine<'_, GitStorage>) -> R,
    ) -> R {
        self.run_with(dev, project, &self.trust, f)
    }

    pub fn run_with<R>(
        &self,
        dev: &Dev,
        project: &str,
        trust: &TrustSet,
        f: impl FnOnce(&mut Engine<'_, GitStorage>) -> R,
    ) -> R {
        let storage = self.storage(dev);
        let mut j = Journal::open(&dev.db()).unwrap();
        let cfg = self.cfg(dev);
        let mut e = Engine::new(
            &storage,
            &mut j,
            &dev.secret,
            trust,
            &cfg,
            project,
            self.git(),
        )
        .unwrap();
        f(&mut e)
    }

    /// 以調整過的 EngineConfig 執行（例如縮小 bundle 上限）。
    pub fn run_cfg<R>(
        &self,
        dev: &Dev,
        project: &str,
        tweak: impl FnOnce(&mut EngineConfig),
        f: impl FnOnce(&mut Engine<'_, GitStorage>) -> R,
    ) -> R {
        let storage = self.storage(dev);
        let mut j = Journal::open(&dev.db()).unwrap();
        let mut cfg = self.cfg(dev);
        tweak(&mut cfg);
        let mut e = Engine::new(
            &storage,
            &mut j,
            &dev.secret,
            &self.trust,
            &cfg,
            project,
            self.git(),
        )
        .unwrap();
        f(&mut e)
    }

    /// 預期 `Engine::new` 失敗，回傳錯誤。
    pub fn engine_new_err(&self, dev: &Dev, project: &str) -> amagi_sync_core::SyncError {
        let storage = self.storage(dev);
        let mut j = Journal::open(&dev.db()).unwrap();
        let cfg = self.cfg(dev);
        let err = match Engine::new(
            &storage,
            &mut j,
            &dev.secret,
            &self.trust,
            &cfg,
            project,
            self.git(),
        ) {
            Ok(_) => panic!("Engine::new 應失敗"),
            Err(e) => e,
        };
        err
    }

    // ───────────── 專案 repo 小工具 ─────────────

    pub fn init_repo(&self, path: &Path) {
        std::fs::create_dir_all(path).unwrap();
        self.git()
            .run_ok(path, &["init", "-q", "-b", "main"])
            .unwrap();
    }

    pub fn commit(&self, repo: &Path, file: &str, content: &[u8], msg: &str) -> String {
        let p = repo.join(file);
        if let Some(parent) = p.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(&p, content).unwrap();
        self.g(repo, &["add", "--", file]);
        self.commit_staged(repo, msg)
    }

    pub fn commit_staged(&self, repo: &Path, msg: &str) -> String {
        let env: Vec<(&str, &OsStr)> = IDENT.iter().map(|(k, v)| (*k, OsStr::new(*v))).collect();
        self.git()
            .run_ok_with(
                repo,
                &["commit", "-q", "-m", msg],
                &RunOpts {
                    env: &env,
                    stdin: None,
                },
            )
            .unwrap();
        self.g(repo, &["rev-parse", "HEAD"])
    }

    pub fn g(&self, repo: &Path, args: &[&str]) -> String {
        self.git().run_ok(repo, args).unwrap()
    }

    /// 帶測試提交者身份執行；失敗回傳 None。
    pub fn try_g_id(&self, repo: &Path, args: &[&str]) -> Option<String> {
        let env: Vec<(&str, &OsStr)> = IDENT.iter().map(|(k, v)| (*k, OsStr::new(*v))).collect();
        let o = self
            .git()
            .run_with(
                repo,
                args,
                &RunOpts {
                    env: &env,
                    stdin: None,
                },
            )
            .unwrap();
        o.success().then(|| o.text())
    }

    pub fn try_g(&self, repo: &Path, args: &[&str]) -> Option<String> {
        let o = self.git().run(repo, args).unwrap();
        o.success().then(|| o.text())
    }

    pub fn remote_head(&self) -> Option<String> {
        self.try_g(
            &self.remote,
            &["rev-parse", "--verify", "-q", "refs/heads/main"],
        )
    }

    pub fn remote_commits(&self) -> usize {
        self.try_g(&self.remote, &["rev-list", "--count", "refs/heads/main"])
            .map(|s| s.parse().unwrap())
            .unwrap_or(0)
    }

    /// 遠端 storage 的檔案原始位元組。
    pub fn remote_file(&self, path: &StoragePath) -> Vec<u8> {
        let head = self.remote_head().unwrap();
        let o = self
            .git()
            .run(
                &self.remote,
                &["cat-file", "blob", &format!("{head}:{}", path.as_str())],
            )
            .unwrap();
        assert!(o.success());
        o.stdout
    }

    /// 測試夾具：在遠端 storage 以現有 head 為 parent 造 commit，設定或移除檔案，並移動 main。
    pub fn forge_storage(&self, edits: &[(&StoragePath, Option<&[u8]>)]) -> String {
        let git = self.git();
        let parent = self.remote_head();
        let idx = self
            .root
            .join(format!("forge-index-{}", self.remote_commits()));
        let env = [("GIT_INDEX_FILE", idx.as_os_str())];
        let opts = RunOpts {
            env: &env,
            stdin: None,
        };
        match &parent {
            Some(p) => git.run_ok_with(&self.remote, &["read-tree", p], &opts),
            None => git.run_ok_with(&self.remote, &["read-tree", "--empty"], &opts),
        }
        .unwrap();
        for (path, bytes) in edits {
            match bytes {
                Some(b) => {
                    let blob = git
                        .run_ok_with(
                            &self.remote,
                            &["hash-object", "-w", "--stdin"],
                            &RunOpts {
                                env: &[],
                                stdin: Some(b),
                            },
                        )
                        .unwrap();
                    let info = format!("100644,{blob},{}", path.as_str());
                    git.run_ok_with(
                        &self.remote,
                        &["update-index", "--add", "--cacheinfo", &info],
                        &opts,
                    )
                    .unwrap();
                }
                None => {
                    let line = format!("0 {}\t{}\n", "0".repeat(40), path.as_str());
                    git.run_ok_with(
                        &self.remote,
                        &["update-index", "--index-info"],
                        &RunOpts {
                            env: &env,
                            stdin: Some(line.as_bytes()),
                        },
                    )
                    .unwrap();
                }
            }
        }
        let tree = git
            .run_ok_with(&self.remote, &["write-tree"], &opts)
            .unwrap();
        let ident: Vec<(&str, &OsStr)> = IDENT.iter().map(|(k, v)| (*k, OsStr::new(*v))).collect();
        let mut args = vec!["commit-tree", tree.as_str()];
        if let Some(p) = &parent {
            args.extend(["-p", p.as_str()]);
        }
        args.extend(["-m", "forged"]);
        let c = git
            .run_ok_with(
                &self.remote,
                &args,
                &RunOpts {
                    env: &ident,
                    stdin: None,
                },
            )
            .unwrap();
        git.run_ok(&self.remote, &["update-ref", "refs/heads/main", &c])
            .unwrap();
        c
    }

    pub fn set_remote_main(&self, sha: &str) {
        self.g(&self.remote, &["update-ref", "refs/heads/main", sha]);
    }

    /// 以 `reader` 的金鑰解開遠端目前的 manifest payload。
    /// 回傳 (payload, digest)。`signers` 為可能的簽章裝置。
    pub fn current_manifest(
        &self,
        reader: &Dev,
        signers: &[&Dev],
        project: &str,
    ) -> (ManifestPayload, String) {
        let bytes = self.remote_file(&StoragePath::manifest(project).unwrap());
        let plain = amagi_crypto::decrypt_bytes(&bytes, reader.secret.identity(), 1 << 22).unwrap();
        let keys: std::collections::BTreeMap<_, _> = signers
            .iter()
            .map(|d| {
                (
                    d.secret.device_id().to_string(),
                    d.secret.signing_key().verifying_key(),
                )
            })
            .collect();
        let v = amagi_crypto::open(&plain, &keys).unwrap();
        (v.payload().clone(), v.digest().to_string())
    }

    /// 以 `signer` 簽章、加密給目前可信裝置，產生 manifest 密文。
    pub fn seal_manifest(
        &self,
        signer: &Dev,
        payload: &ManifestPayload,
        recipients: &[&Dev],
    ) -> Vec<u8> {
        let (env, _) = amagi_crypto::seal(
            payload,
            signer.secret.device_id(),
            signer.secret.signing_key(),
        )
        .unwrap();
        let r: Vec<_> = recipients
            .iter()
            .map(|d| d.secret.identity().to_public())
            .collect();
        amagi_crypto::encrypt_bytes(&env, &r).unwrap()
    }

    pub fn storage_head_of(&self, dev: &Dev) -> Option<String> {
        self.storage(dev).last_verified_head().unwrap()
    }
}
