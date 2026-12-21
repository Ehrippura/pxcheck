//! 驗證比對核心用的命令列工具：`pxcheck-cli [選項] <資料夾>`。

mod args;
mod progress;
mod report;

use std::ffi::OsString;
use std::path::Path;
use std::process::ExitCode;
use std::sync::atomic::AtomicBool;

use args::{Command, LANGUAGES, Resolved};
use pxcheck_core::{HashCache, PerceptualHasher};

// 文字放在 locales/cli.yml
rust_i18n::i18n!("locales", fallback = "zh-TW");

fn main() -> ExitCode {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    // 先套用 --lang 指定的語言，之後的訊息（包括參數錯誤）都用這個語言
    rust_i18n::set_locale(LANGUAGES[0]);
    match args::language(&args) {
        Ok(language) => rust_i18n::set_locale(language),
        Err(error) => {
            eprintln!("{}\n\n{}", report::args_error(&error), report::usage());
            return ExitCode::from(2);
        }
    }

    let command = match args::parse(args) {
        Ok(command) => command,
        Err(error) => {
            eprintln!("{}\n\n{}", report::args_error(&error), report::usage());
            return ExitCode::from(2);
        }
    };

    let args = match command {
        Command::Help => {
            println!("{}", report::usage());
            return ExitCode::SUCCESS;
        }
        Command::Analyze(args) => args,
    };
    let Resolved {
        folder,
        options,
        hasher,
        cache: cache_path,
    } = match args.resolve() {
        Ok(resolved) => resolved,
        Err(error) => {
            eprintln!("{}", report::args_error(&error));
            return ExitCode::from(2);
        }
    };

    let mut cache = cache_path
        .as_deref()
        .and_then(|path| load_cache(path, hasher.as_ref()));

    let progress = progress::ProgressLine::new();
    let result = pxcheck_core::analyze(
        &folder,
        &options,
        hasher.as_ref(),
        cache.as_mut(),
        &AtomicBool::new(false),
        &|event| progress.update(event),
    );
    progress.finish();

    if let (Some(cache), Some(path), Ok(_)) = (&cache, &cache_path, &result)
        && let Err(error) = cache.save(path)
    {
        eprintln!("{}", report::cache_save_error(path, &error));
    }

    match result {
        Ok(analysis) => {
            print!("{}", report::analysis(&folder, &options, &analysis));
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("{}", report::analyze_error(&error));
            ExitCode::FAILURE
        }
    }
}

/// 讀取快取檔；無法讀取時提示，這次不使用快取。
fn load_cache(path: &Path, hasher: &dyn PerceptualHasher) -> Option<HashCache> {
    match HashCache::load(path, hasher) {
        Ok(cache) => Some(cache),
        Err(error) => {
            eprintln!("{}", report::cache_load_error(path, &error));
            None
        }
    }
}
