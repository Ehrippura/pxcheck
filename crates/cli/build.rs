fn main() {
    // rust-i18n 的 i18n! 在編譯時讀取語系檔，但 cargo 不知道這個相依：
    // 沒有這行的話，只改語系檔不會重新編譯，程式會繼續顯示舊文字。
    println!("cargo:rerun-if-changed=locales");
}
