//! 指令定義與執行。所有同步動作都在 [`SyncLock`] 之下進行（UI 與 CLI 共用同一把鎖）。

use std::path::{Path, PathBuf};

use amagi_crypto::DevicePublic;
use amagi_git_adapter::{validate_remote_url, ConfigPolicy, Git, GitExe};
use amagi_journal::{Journal, JournalError, SyncLock};
use amagi_keystore::KeyStore;
use amagi_storage_git::GitStorage;
use amagi_sync_core::{
    cleanup_temp, Engine, EngineConfig, PullOutcome, PushOutcome, SyncError, TrustSet,
    DEFAULT_MAX_BUNDLE_BYTES,
};
use clap::{Parser, Subcommand};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

pub const EXIT_OK: u8 = 0;
pub const EXIT_REFUSED: u8 = 1;
pub const EXIT_ERROR: u8 = 3;
pub const EXIT_BUSY: u8 = 4;

#[derive(Parser)]
#[command(
    name = "amagi-sync",
    version,
    about = "Amagi Sync：以加密 Git Bundle 在自己的裝置間同步已提交的版本"
)]
pub struct Cli {
    /// 以單一 JSON 物件輸出
    #[arg(long, global = true)]
    pub json: bool,
    /// 資料目錄（預設 %LOCALAPPDATA%\AmagiSync）
    #[arg(long, global = true, env = "AMAGI_SYNC_HOME")]
    pub data_dir: Option<PathBuf>,
    #[command(subcommand)]
    pub cmd: Cmd,
}

#[derive(Subcommand)]
pub enum Cmd {
    /// 初始化本機：產生裝置金鑰、建立資料庫、固定 Git 執行檔路徑
    Init {
        /// Git 執行檔絕對路徑；省略時從 PATH 尋找並顯示結果
        #[arg(long)]
        git: Option<PathBuf>,
    },
    /// 裝置金鑰與配對
    Device {
        #[command(subcommand)]
        cmd: DeviceCmd,
    },
    /// 保管庫（GitHub Private repository）設定
    Storage {
        #[command(subcommand)]
        cmd: StorageCmd,
    },
    /// 專案登記
    Project {
        #[command(subcommand)]
        cmd: ProjectCmd,
    },
    /// 取得保管庫最新版本並顯示本機分支與已發布版本的關係（不改工作區）
    Status {
        #[arg(long)]
        repo: PathBuf,
    },
    /// 只取得並驗證已發布版本到隔離 ref（不改工作區）
    Fetch {
        #[arg(long)]
        repo: PathBuf,
    },
    /// 在條件成立時 fast-forward 本機分支
    Pull {
        #[arg(long)]
        repo: PathBuf,
    },
    /// 發布本機已提交的新版本
    Push {
        #[arg(long)]
        repo: PathBuf,
        /// 工作區有未提交變更時，確認只同步已提交內容
        #[arg(long)]
        allow_dirty: bool,
    },
    /// 新裝置：登記專案並由保管庫還原到不存在或空的目錄
    Restore {
        #[arg(long)]
        project_id: String,
        #[arg(long)]
        repo: PathBuf,
        #[arg(long, default_value = "main")]
        branch: String,
    },
    /// 顯示專案的本機操作紀錄
    History {
        #[arg(long)]
        repo: PathBuf,
    },
    /// 啟動恢復：清理殘留並查證中斷的操作
    Recover {
        #[arg(long)]
        repo: PathBuf,
    },
}

#[derive(Subcommand)]
pub enum DeviceCmd {
    /// 顯示本機裝置資訊與指紋
    Show,
    /// 輸出本機公開資訊（JSON），交給另一台裝置配對
    Export,
    /// 加入對方裝置；須輸入在對方裝置上看到的指紋
    Add {
        /// `device export` 產生的檔案
        file: PathBuf,
        #[arg(long)]
        fingerprint: String,
    },
    /// 列出可信裝置與復原金鑰
    List,
    /// 撤銷裝置：之後的發布不再加密給它
    Revoke { device_id: String },
    /// 產生離線復原金鑰；祕密只顯示這一次，不寫入本機
    RecoveryKey {
        /// 確認要在畫面上顯示祕密
        #[arg(long)]
        show_secret: bool,
    },
}

#[derive(Subcommand)]
pub enum StorageCmd {
    /// 設定保管庫遠端 URL（不得含帳密或參數；認證交給 Git Credential Manager 或 SSH）
    Add {
        #[arg(long)]
        url: String,
    },
    /// 顯示保管庫設定與最後驗證的 head（不連網）
    Info,
}

#[derive(Subcommand)]
pub enum ProjectCmd {
    /// 登記本機既有 repo；第二台裝置請以 --project-id 使用相同 ID
    Add {
        #[arg(long)]
        repo: PathBuf,
        #[arg(long, default_value = "main")]
        branch: String,
        #[arg(long)]
        project_id: Option<String>,
    },
    /// 列出已登記專案
    List,
}

pub struct Out {
    pub code: u8,
    pub json: Value,
    pub text: String,
}

impl Out {
    fn ok(json: Value, text: impl Into<String>) -> Out {
        Out {
            code: EXIT_OK,
            json,
            text: text.into(),
        }
    }
}

/// 不含祕密的本機設定。
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Config {
    git_path: PathBuf,
    storage_id: Option<String>,
}

struct Home {
    dir: PathBuf,
}

type Res<T> = Result<T, String>;

impl Home {
    fn new(dir: Option<PathBuf>) -> Res<Home> {
        let dir = match dir {
            Some(d) => d,
            None => std::env::var_os("LOCALAPPDATA")
                .map(|p| PathBuf::from(p).join("AmagiSync"))
                .ok_or("找不到 LOCALAPPDATA，請以 --data-dir 指定資料目錄")?,
        };
        if !dir.is_absolute() {
            return Err("資料目錄須為絕對路徑".into());
        }
        Ok(Home { dir })
    }
    fn config_path(&self) -> PathBuf {
        self.dir.join("config.json")
    }
    fn db(&self) -> PathBuf {
        self.dir.join("amagi.db")
    }
    fn keys(&self) -> KeyStore {
        KeyStore::new(&self.dir.join("keys"))
    }
    fn tmp(&self) -> PathBuf {
        self.dir.join("tmp")
    }
    fn no_hooks(&self) -> PathBuf {
        self.dir.join("no-hooks")
    }
    fn mirror(&self, storage_id: &str) -> PathBuf {
        self.dir.join("mirrors").join(format!("{storage_id}.git"))
    }
    fn lock(&self) -> Res<SyncLock> {
        SyncLock::try_acquire(&self.dir.join("amagi.lock")).map_err(|e| match e {
            JournalError::Busy => BUSY.to_string(),
            other => other.to_string(),
        })
    }
    fn load_config(&self) -> Res<Config> {
        let bytes = std::fs::read(self.config_path())
            .map_err(|_| "尚未初始化，請先執行 amagi-sync init".to_string())?;
        serde_json::from_slice(&bytes).map_err(|e| format!("config.json 格式錯誤：{e}"))
    }
    fn save_config(&self, c: &Config) -> Res<()> {
        let tmp = self.dir.join("config.json.tmp");
        std::fs::write(
            &tmp,
            serde_json::to_vec_pretty(c).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, self.config_path()).map_err(|e| e.to_string())
    }
    fn git(&self, c: &Config) -> Res<Git> {
        let exe = GitExe::at(&c.git_path).map_err(|e| e.to_string())?;
        Ok(Git::new(exe, ConfigPolicy::Inherit))
    }
}

const BUSY: &str = "另一個 Amagi Sync 操作正在進行（UI 或 CLI），請稍後再試";

/// 絕對化並正規化路徑（存在時取 canonical，去掉 Windows 的 `\\?\` 前綴）。
fn normalize(p: &Path) -> Res<PathBuf> {
    let abs = if p.is_absolute() {
        p.to_path_buf()
    } else {
        std::env::current_dir().map_err(|e| e.to_string())?.join(p)
    };
    let c = if abs.exists() {
        std::fs::canonicalize(&abs).map_err(|e| e.to_string())?
    } else {
        abs
    };
    let s = c.to_string_lossy();
    Ok(PathBuf::from(
        s.strip_prefix(r"\\?\").unwrap_or(&s).to_string(),
    ))
}

pub fn run(cli: Cli) -> Out {
    let home = match Home::new(cli.data_dir) {
        Ok(h) => h,
        Err(e) => return error(e),
    };
    let r = match cli.cmd {
        Cmd::Init { git } => init(&home, git),
        Cmd::Device { cmd } => device(&home, cmd),
        Cmd::Storage { cmd } => storage(&home, cmd),
        Cmd::Project { cmd } => project(&home, cmd),
        Cmd::Status { repo } => with_engine(&home, &repo, |e| {
            let s = e.status().map_err(sync_err)?;
            let rel = s.relation.map(|r| format!("{r:?}"));
            Ok(Out::ok(
                json!({
                    "published": s.fetched.published,
                    "generation": s.fetched.generation,
                    "local": s.preflight.local,
                    "relation": rel,
                    "dirty": s.preflight.dirty,
                    "on_branch": s.preflight.on_branch,
                    "unsupported": s.preflight.unsupported,
                }),
                format!(
                    "已發布：{}（第 {} 代）\n本機：{}\n關係：{}\n未提交變更：{}{}",
                    s.fetched.published.as_deref().unwrap_or("尚未發布"),
                    s.fetched
                        .generation
                        .map(|g| g.to_string())
                        .unwrap_or_else(|| "—".into()),
                    s.preflight.local.as_deref().unwrap_or("分支尚未建立"),
                    rel.as_deref().unwrap_or("—"),
                    if s.preflight.dirty { "有" } else { "無" },
                    if s.preflight.unsupported.is_empty() {
                        String::new()
                    } else {
                        format!("\n不支援：{}", s.preflight.unsupported.join("；"))
                    }
                ),
            ))
        }),
        Cmd::Fetch { repo } => with_engine(&home, &repo, |e| {
            let f = e.fetch().map_err(sync_err)?;
            Ok(Out::ok(
                json!({"published": f.published, "generation": f.generation, "applied": f.applied}),
                format!(
                    "已取得：{}（套用 {} 個物件）",
                    f.published.as_deref().unwrap_or("尚未發布"),
                    f.applied
                ),
            ))
        }),
        Cmd::Pull { repo } => with_engine(&home, &repo, |e| {
            let o = e.pull().map_err(sync_err)?;
            Ok(pull_out(o))
        }),
        Cmd::Push { repo, allow_dirty } => with_engine(&home, &repo, |e| {
            let o = e.push(allow_dirty).map_err(sync_err)?;
            Ok(push_out(o))
        }),
        Cmd::Restore {
            project_id,
            repo,
            branch,
        } => restore(&home, &project_id, &repo, &branch),
        Cmd::History { repo } => history(&home, &repo),
        Cmd::Recover { repo } => with_engine(&home, &repo, |e| {
            let r = e.recover().map_err(sync_err)?;
            let items: Vec<Value> = r
                .iter()
                .map(|x| json!({"operation_id": x.operation_id, "state": format!("{:?}", x.state)}))
                .collect();
            Ok(Out::ok(
                json!({"resolved": items}),
                format!("已查證 {} 筆中斷的操作", r.len()),
            ))
        }),
    };
    r.unwrap_or_else(|e| {
        if e == BUSY {
            Out {
                code: EXIT_BUSY,
                json: json!({"error": e}),
                text: e,
            }
        } else {
            error(e)
        }
    })
}

fn error(e: String) -> Out {
    Out {
        code: EXIT_ERROR,
        json: json!({"error": e}),
        text: format!("錯誤：{e}"),
    }
}

fn sync_err(e: SyncError) -> String {
    e.to_string()
}

fn push_out(o: PushOutcome) -> Out {
    let (code, text) = match &o {
        PushOutcome::Published {
            generation,
            checkpoint,
            ..
        } => (
            EXIT_OK,
            format!(
                "已發布第 {generation} 代{}，並已確認遠端可讀",
                if *checkpoint { "（完整 checkpoint）" } else { "" }
            ),
        ),
        PushOutcome::NothingToPush => (EXIT_OK, "已是最新，無需發布".into()),
        PushOutcome::RefusedDirty => (
            EXIT_REFUSED,
            "工作區有未提交變更。只會同步已提交內容；確認後請加 --allow-dirty".into(),
        ),
        PushOutcome::RefusedBehind(n) => (EXIT_REFUSED, format!("本機落後已發布版本 {n} 個 commit，請先 Pull")),
        PushOutcome::RefusedDiverged(a, b) => (
            EXIT_REFUSED,
            format!("版本分歧（本機多 {a}、遠端多 {b}）。請以 SourceTree 合併 refs/remotes/amagi 後再 Push"),
        ),
        PushOutcome::RefusedUnrelated => (EXIT_REFUSED, "本機與已發布版本沒有共同歷史，拒絕發布".into()),
        PushOutcome::RefusedUnborn => (EXIT_REFUSED, "選定分支尚未有任何 commit".into()),
        PushOutcome::GaveUp { .. } => (EXIT_REFUSED, "保管庫持續被其他發布搶先，已停止重試；請稍後再試".into()),
    };
    Out {
        code,
        json: json!({"outcome": format!("{o:?}")}),
        text,
    }
}

fn pull_out(o: PullOutcome) -> Out {
    let (code, text) = match &o {
        PullOutcome::NothingPublished => (EXIT_OK, "此專案尚未發布".into()),
        PullOutcome::Initialized(t) => (EXIT_OK, format!("已建立分支於 {t}")),
        PullOutcome::UpToDate => (EXIT_OK, "已是最新".into()),
        PullOutcome::FastForwarded { from, to } => (EXIT_OK, format!("已 fast-forward：{from} → {to}")),
        PullOutcome::LocalAhead(n) => (EXIT_OK, format!("本機領先 {n} 個 commit，可 Push")),
        PullOutcome::RefusedDiverged(a, b) => (
            EXIT_REFUSED,
            format!("版本分歧（本機多 {a}、遠端多 {b}）。已更新 refs/remotes/amagi，請以 SourceTree 手動合併"),
        ),
        PullOutcome::RefusedUnrelated => (EXIT_REFUSED, "本機與已發布版本沒有共同歷史，未變更工作區".into()),
        PullOutcome::RefusedDirty => (EXIT_REFUSED, "工作區有未提交變更，未變更工作區；已更新 refs/remotes/amagi".into()),
        PullOutcome::RefusedNotOnBranch => (
            EXIT_REFUSED,
            "目前不在選定分支，未變更工作區；已更新 refs/remotes/amagi".into(),
        ),
    };
    Out {
        code,
        json: json!({"outcome": format!("{o:?}")}),
        text,
    }
}

// ───────────── init／device／storage／project ─────────────

fn init(home: &Home, git: Option<PathBuf>) -> Res<Out> {
    std::fs::create_dir_all(&home.dir).map_err(|e| e.to_string())?;
    let _lock = home.lock()?;
    if home.config_path().exists() {
        return Err("此資料目錄已初始化；不會覆蓋既有設定與金鑰".into());
    }
    let exe = match git {
        Some(p) => GitExe::at(p),
        None => GitExe::discover(),
    }
    .map_err(|e| e.to_string())?;
    for d in [home.tmp(), home.no_hooks(), home.dir.join("mirrors")] {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    let public = home.keys().init_device().map_err(|e| e.to_string())?;
    Journal::open(&home.db()).map_err(|e| e.to_string())?;
    home.save_config(&Config {
        git_path: exe.path().to_path_buf(),
        storage_id: None,
    })?;
    Ok(Out::ok(
        json!({
            "device_id": public.device_id,
            "fingerprint": public.fingerprint(),
            "git_path": exe.path(),
            "git_version": exe.version().to_string(),
            "data_dir": home.dir,
        }),
        format!(
            "已初始化。\n裝置 ID：{}\n指紋：{}\nGit：{}（{}）— 請確認這是您信任的 Git\n資料目錄：{}",
            public.device_id,
            public.fingerprint(),
            exe.path().display(),
            exe.version(),
            home.dir.display()
        ),
    ))
}

fn device(home: &Home, cmd: DeviceCmd) -> Res<Out> {
    let ks = home.keys();
    match cmd {
        DeviceCmd::Show => {
            let p = ks.load_device().map_err(|e| e.to_string())?.public();
            Ok(Out::ok(
                json!({"device_id": p.device_id, "fingerprint": p.fingerprint()}),
                format!("裝置 ID：{}\n指紋：{}", p.device_id, p.fingerprint()),
            ))
        }
        DeviceCmd::Export => {
            let p = ks.load_device().map_err(|e| e.to_string())?.public();
            let v = serde_json::to_value(&p).map_err(|e| e.to_string())?;
            Ok(Out::ok(v.clone(), v.to_string()))
        }
        DeviceCmd::Add { file, fingerprint } => {
            let _lock = home.lock()?;
            let bytes = std::fs::read(&file).map_err(|e| e.to_string())?;
            let p: DevicePublic =
                serde_json::from_slice(&bytes).map_err(|e| format!("裝置檔格式錯誤：{e}"))?;
            ks.add_device(&p, &fingerprint).map_err(|e| e.to_string())?;
            Ok(Out::ok(
                json!({"added": p.device_id}),
                format!(
                    "已加入可信裝置 {}。下次 Push 會發布新的完整 checkpoint",
                    p.device_id
                ),
            ))
        }
        DeviceCmd::List => {
            let me = ks.load_device().map_err(|e| e.to_string())?;
            let t = ks.load_trust().map_err(|e| e.to_string())?;
            let row = |d: &DevicePublic, role: &str| {
                json!({"device_id": d.device_id, "fingerprint": d.fingerprint(), "role": role,
                       "this_device": d.device_id == me.device_id()})
            };
            let items: Vec<Value> = t
                .devices
                .iter()
                .map(|d| row(d, "device"))
                .chain(t.recovery.iter().map(|d| row(d, "recovery")))
                .chain(t.revoked.iter().map(|d| row(d, "revoked")))
                .collect();
            let text = items
                .iter()
                .map(|v| {
                    format!(
                        "{} {} {}{}",
                        v["role"].as_str().unwrap_or(""),
                        v["device_id"].as_str().unwrap_or(""),
                        v["fingerprint"].as_str().unwrap_or(""),
                        if v["this_device"] == true {
                            "（本機）"
                        } else {
                            ""
                        }
                    )
                })
                .collect::<Vec<_>>()
                .join("\n");
            Ok(Out::ok(json!({"devices": items}), text))
        }
        DeviceCmd::Revoke { device_id } => {
            let _lock = home.lock()?;
            ks.revoke_device(&device_id).map_err(|e| e.to_string())?;
            Ok(Out::ok(
                json!({"revoked": device_id}),
                "已撤銷。之後的發布不再加密給該裝置；撤銷前已取得的舊資料無法追回",
            ))
        }
        DeviceCmd::RecoveryKey { show_secret } => {
            if !show_secret {
                return Err("復原金鑰的祕密只會顯示一次；確認要顯示請加 --show-secret".into());
            }
            let _lock = home.lock()?;
            let (p, secret) = ks.create_recovery_key().map_err(|e| e.to_string())?;
            Ok(Out::ok(
                json!({"recovery_id": p.device_id, "fingerprint": p.fingerprint(), "secret": secret.as_str()}),
                format!(
                    "請離線保存下列祕密（不會再次顯示，也未寫入本機）：\n{}\n復原金鑰 ID：{}",
                    secret.as_str(),
                    p.device_id
                ),
            ))
        }
    }
}

fn storage(home: &Home, cmd: StorageCmd) -> Res<Out> {
    match cmd {
        StorageCmd::Add { url } => {
            validate_remote_url(&url).map_err(|e| e.to_string())?;
            let _lock = home.lock()?;
            let mut cfg = home.load_config()?;
            if cfg.storage_id.is_some() {
                return Err("M1 每台裝置只支援一個保管庫，已設定".into());
            }
            let id = uuid::Uuid::new_v4().to_string();
            let j = Journal::open(&home.db()).map_err(|e| e.to_string())?;
            j.add_storage(&id, &url, &home.mirror(&id))
                .map_err(|e| e.to_string())?;
            cfg.storage_id = Some(id.clone());
            home.save_config(&cfg)?;
            Ok(Out::ok(
                json!({"storage_id": id, "url": url}),
                format!("已設定保管庫：{url}"),
            ))
        }
        StorageCmd::Info => {
            let cfg = home.load_config()?;
            let id = cfg.storage_id.ok_or("尚未設定保管庫")?;
            let j = Journal::open(&home.db()).map_err(|e| e.to_string())?;
            let row = j
                .storage(&id)
                .map_err(|e| e.to_string())?
                .ok_or("保管庫資料遺失")?;
            Ok(Out::ok(
                json!({"storage_id": row.storage_id, "url": row.url, "mirror": row.mirror_path,
                       "last_verified_head": row.last_verified_head}),
                format!(
                    "保管庫：{}\n本機鏡像：{}\n最後驗證的 head：{}",
                    row.url,
                    row.mirror_path,
                    row.last_verified_head.as_deref().unwrap_or("—")
                ),
            ))
        }
    }
}

fn project(home: &Home, cmd: ProjectCmd) -> Res<Out> {
    match cmd {
        ProjectCmd::Add {
            repo,
            branch,
            project_id,
        } => {
            let _lock = home.lock()?;
            let cfg = home.load_config()?;
            let sid = cfg.storage_id.ok_or("尚未設定保管庫")?;
            let repo = normalize(&repo)?;
            let id = project_id.unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
            let mut j = Journal::open(&home.db()).map_err(|e| e.to_string())?;
            j.add_project(&id, &sid, &repo, &[branch.as_str()])
                .map_err(|e| e.to_string())?;
            Ok(Out::ok(
                json!({"project_id": id, "repo": repo, "branch": branch}),
                format!(
                    "已登記專案 {id}\n路徑：{}\n分支：{branch}\n另一台裝置請以 --project-id {id} 登記同一專案",
                    repo.display()
                ),
            ))
        }
        ProjectCmd::List => {
            let j = Journal::open(&home.db()).map_err(|e| e.to_string())?;
            let ps = j.projects().map_err(|e| e.to_string())?;
            let items: Vec<Value> = ps
                .iter()
                .map(|p| json!({"project_id": p.project_id, "repo": p.repo_path, "branches": p.branches}))
                .collect();
            let text = ps
                .iter()
                .map(|p| {
                    format!(
                        "{} {} [{}]",
                        p.project_id,
                        p.repo_path,
                        p.branches.join(",")
                    )
                })
                .collect::<Vec<_>>()
                .join("\n");
            Ok(Out::ok(json!({"projects": items}), text))
        }
    }
}

// ───────────── 同步指令 ─────────────

fn engine_parts(home: &Home) -> Res<(Config, GitStorage, amagi_crypto::DeviceSecret, TrustSet)> {
    let cfg = home.load_config()?;
    let sid = cfg.storage_id.clone().ok_or("尚未設定保管庫")?;
    let j = Journal::open(&home.db()).map_err(|e| e.to_string())?;
    let row = j
        .storage(&sid)
        .map_err(|e| e.to_string())?
        .ok_or("保管庫資料遺失")?;
    let storage = GitStorage::open(home.git(&cfg)?, Path::new(&row.mirror_path), &row.url)
        .map_err(|e| e.to_string())?;
    let ks = home.keys();
    let device = ks.load_device().map_err(|e| e.to_string())?;
    let t = ks.load_trust().map_err(|e| e.to_string())?;
    let trust = TrustSet::full(t.devices, t.recovery, t.revoked).map_err(sync_err)?;
    Ok((cfg, storage, device, trust))
}

fn engine_config(home: &Home) -> EngineConfig {
    EngineConfig {
        tmp_dir: home.tmp(),
        no_hooks_dir: home.no_hooks(),
        run_user_hooks: false,
        max_bundle_bytes: DEFAULT_MAX_BUNDLE_BYTES,
    }
}

fn with_engine(
    home: &Home,
    repo: &Path,
    f: impl FnOnce(&mut Engine<'_, GitStorage>) -> Res<Out>,
) -> Res<Out> {
    let _lock = home.lock()?;
    let repo = normalize(repo)?;
    let (cfg, storage, device, trust) = engine_parts(home)?;
    let mut j = Journal::open(&home.db()).map_err(|e| e.to_string())?;
    let project = j
        .project_by_path(&repo)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| format!("此路徑尚未登記為專案：{}", repo.display()))?;
    let ecfg = engine_config(home);
    let git = home.git(&cfg)?;
    let mut e = Engine::new(
        &storage,
        &mut j,
        &device,
        &trust,
        &ecfg,
        &project.project_id,
        git,
    )
    .map_err(sync_err)?;
    f(&mut e)
}

fn restore(home: &Home, project_id: &str, repo: &Path, branch: &str) -> Res<Out> {
    let lock = home.lock()?;
    let repo = normalize(repo)?;
    let (cfg, storage, device, trust) = engine_parts(home)?;
    let sid = cfg.storage_id.clone().ok_or("尚未設定保管庫")?;
    let mut j = Journal::open(&home.db()).map_err(|e| e.to_string())?;
    if j.project(project_id).map_err(|e| e.to_string())?.is_none() {
        j.add_project(project_id, &sid, &repo, &[branch])
            .map_err(|e| e.to_string())?;
    }
    let ecfg = engine_config(home);
    cleanup_temp(&ecfg.tmp_dir).map_err(sync_err)?;
    let git = home.git(&cfg)?;
    let mut e =
        Engine::new(&storage, &mut j, &device, &trust, &ecfg, project_id, git).map_err(sync_err)?;
    let o = e.restore_new().map_err(sync_err)?;
    drop(e);
    drop(lock);
    Ok(pull_out(o))
}

fn history(home: &Home, repo: &Path) -> Res<Out> {
    let repo = normalize(repo)?;
    let j = Journal::open(&home.db()).map_err(|e| e.to_string())?;
    let p = j
        .project_by_path(&repo)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| format!("此路徑尚未登記為專案：{}", repo.display()))?;
    let ops = j.history(&p.project_id).map_err(|e| e.to_string())?;
    let items: Vec<Value> = ops
        .iter()
        .map(|o| {
            json!({"operation_id": o.operation_id, "kind": format!("{:?}", o.kind),
                   "state": format!("{:?}", o.state), "generation": o.generation,
                   "started_at": o.started_at, "finished_at": o.finished_at, "detail": o.detail})
        })
        .collect();
    let text = ops
        .iter()
        .map(|o| {
            format!(
                "{} {:?} {:?}{}",
                o.started_at,
                o.kind,
                o.state,
                o.detail
                    .as_deref()
                    .map(|d| format!(" — {d}"))
                    .unwrap_or_default()
            )
        })
        .collect::<Vec<_>>()
        .join("\n");
    Ok(Out::ok(json!({"history": items}), text))
}
