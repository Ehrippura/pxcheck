//! 驗證比對核心用的命令列工具：`pxcheck-cli [選項] <資料夾>`。

mod args;
mod progress;
mod report;

use std::process::ExitCode;
use std::sync::atomic::AtomicBool;

use args::{Command, Resolved};

// 文字放在 locales/cli.yml
rust_i18n::i18n!("locales", fallback = "zh-TW");

fn main() -> ExitCode {
    rust_i18n::set_locale("zh-TW");

    let command = match args::parse(std::env::args_os().skip(1)) {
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
    } = match args.resolve() {
        Ok(resolved) => resolved,
        Err(error) => {
            eprintln!("{}", report::args_error(&error));
            return ExitCode::from(2);
        }
    };

    let progress = progress::ProgressLine::new();
    let result = pxcheck_core::analyze(
        &folder,
        &options,
        hasher.as_ref(),
        &AtomicBool::new(false),
        &|event| progress.update(event),
    );
    progress.finish();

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
