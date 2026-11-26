//! `amagi-sync` 命令列介面。
//!
//! - 不互動、不提示：需要使用者確認的事以明確旗標表達（例如 `--allow-dirty`、`--show-secret`）。
//! - 輸出：預設為人類可讀文字；`--json` 時 stdout 只有一個 JSON 物件。
//! - exit code：0 成功；1 已安全拒絕（例如落後、分歧、工作區不乾淨）；2 參數錯誤；3 錯誤；4 另一操作進行中。
//! - 資料目錄預設 `%LOCALAPPDATA%\AmagiSync`（預設只有本人可讀寫）；可用 `--data-dir` 或 `AMAGI_SYNC_HOME` 指定。
//! - 不寫 log 檔；錯誤訊息皆經遮罩（見 git-adapter）。

mod app;

use std::process::ExitCode;

use clap::Parser;

fn main() -> ExitCode {
    let cli = app::Cli::parse();
    let json = cli.json;
    let out = app::run(cli);
    if json {
        println!("{}", out.json);
    } else if !out.text.is_empty() {
        if out.code >= 3 {
            eprintln!("{}", out.text);
        } else {
            println!("{}", out.text);
        }
    }
    ExitCode::from(out.code)
}
