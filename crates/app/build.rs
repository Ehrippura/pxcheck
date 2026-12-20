fn main() {
    // rust-i18n 的 i18n! 在編譯時讀取語系檔，但 cargo 不知道這個相依：
    // 沒有這行的話，只改語系檔不會重新編譯，程式會繼續顯示舊文字。
    println!("cargo:rerun-if-changed=locales");

    // Windows：把圖示嵌入 exe（resources/windows/pxcheck.rc）。其他平台不做事。
    println!("cargo:rerun-if-changed=resources/windows");
    embed_resource::compile(
        "resources/windows/pxcheck.rc",
        embed_resource::ParamsIncludeDirs(["resources/windows"]),
    )
    .manifest_optional()
    .unwrap();
}
