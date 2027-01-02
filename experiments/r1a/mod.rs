mod check;
use check::{NAME, selected};
pub use check::{SAMPLE, check};

pub const LABEL: &str = "試験用の文章";
pub const ACTIONS: [&str; 3] = ["文字を確認", "開く", "名前を付けて保存"];

fn trial_directory() -> std::path::PathBuf {
    std::env::temp_dir().join("saga-r1a")
}

#[test]
fn picker_uses_the_temporary_directory_not_the_launch_directory() {
    assert_eq!(trial_directory(), std::env::temp_dir().join("saga-r1a"));
}

pub fn choose(dialog: rfd::FileDialog, save: bool) -> &'static str {
    let dir = trial_directory();
    if !dir.is_absolute() || std::fs::create_dir_all(&dir).is_err() {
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
