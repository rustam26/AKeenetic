use std::cell::Cell;

thread_local! {
    static ENGLISH: Cell<bool> = const { Cell::new(false) };
}

pub fn request(body: &serde_json::Value) -> &'static str {
    if body["lang"] == "en" { "en" } else { "ru" }
}

pub fn english() -> bool {
    ENGLISH.get()
}

// Each Tauri command runs synchronously on a blocking worker. Restore its previous locale on exit.
pub fn with_language<T>(lang: &str, f: impl FnOnce() -> T) -> T {
    struct Restore(bool);
    impl Drop for Restore {
        fn drop(&mut self) {
            ENGLISH.set(self.0);
        }
    }
    let _restore = Restore(ENGLISH.replace(lang == "en"));
    f()
}

pub fn inherit<T>(task: impl FnOnce() -> T) -> impl FnOnce() -> T {
    let lang = if english() { "en" } else { "ru" };
    move || with_language(lang, task)
}

macro_rules! tr {
    ($ru:literal, $en:literal) => {
        if $crate::locale::english() { $en } else { $ru }
    };
}

macro_rules! tr_fmt {
    ($ru:literal, $en:literal $(, $arg:expr)* $(,)?) => {
        if $crate::locale::english() { format!($en $(,$arg)*) }
        else { format!($ru $(,$arg)*) }
    };
}
