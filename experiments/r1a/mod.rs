mod check;
use check::{NAME, selected};
pub use check::{SAMPLE, check};

pub const LABEL: &str = "試験用の文章";
pub const ACTIONS: [&str; 3] = ["文字を確認", "開く", "名前を付けて保存"];

pub fn choose(dialog: rfd::FileDialog, save: bool) -> &'static str {
    let Ok(dir) = std::env::current_dir() else {
        return "試験場所を確認してください";
    };
    if !dir.ends_with("r1a/dialog") {
        return "試験場所を確認してください";
    }
    let dialog = dialog.set_directory(&dir).set_file_name(NAME);
    let choice = if save {
        dialog.save_file()
    } else {
        dialog.pick_file()
    };
    selected(choice.as_deref(), &dir.join(NAME))
}
