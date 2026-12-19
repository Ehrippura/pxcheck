//! 驗證比對核心用的命令列工具。
//!
//! M0：`pxcheck-cli <資料夾>` 只輸出資料夾第一層的圖片數量。

use std::path::PathBuf;
use std::process::ExitCode;

fn main() -> ExitCode {
    let Some(dir) = std::env::args_os().nth(1).map(PathBuf::from) else {
        eprintln!("用法：pxcheck-cli <資料夾>");
        return ExitCode::from(2);
    };

    match pxcheck_core::count_images(&dir) {
        Ok(count) => {
            println!("{}：{count} 張圖片", dir.display());
            ExitCode::SUCCESS
        }
        Err(err) => {
            eprintln!("無法讀取 {}：{err}", dir.display());
            ExitCode::FAILURE
        }
    }
}
