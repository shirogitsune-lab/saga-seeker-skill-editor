//! Only freshly generated local trials. No user-supplied input files.
use super::sheet;
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Write},
    os::windows::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

static RUN: AtomicU64 = AtomicU64::new(0);
pub(super) struct Run {
    dir: PathBuf,
    // Sharing read access only pins the original against writes and renames
    // through aliases. Keep the previous output pinned through the next dialog.
    _original: File,
    _directory: File,
    last: Option<(PathBuf, File)>,
    uncertain: bool,
}

#[derive(Debug)]
pub(super) enum Failure {
    Unsafe,
    Invalid,
    Io(io::Error),
    Unconfirmed,
}
impl From<io::Error> for Failure {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}

impl Failure {
    pub(super) fn message(&self) -> &'static str {
        match self {
            Self::Unsafe => "試験用フォルダーで edited-2.html など未使用の名前を選んでください。",
            Self::Invalid => {
                "原本または編集結果を確認できません。入力を残したまま保存を中止しました。"
            }
            Self::Unconfirmed => {
                "保存先が更新された可能性があります。再保存せず、保存先の内容を確認してください。"
            }
            Self::Io(e) if e.kind() == io::ErrorKind::StorageFull => {
                "空き容量が不足しています。容量を確保して再度保存してください。"
            }
            Self::Io(e) if matches!(e.raw_os_error(), Some(32 | 33)) => {
                "保存先が使用中です。閉じてから edited-2.html などの別名で保存してください。"
            }
            Self::Io(_) => "保存できません。保存先の権限と空き容量を確認してください。",
        }
    }
}

fn pinned(path: &Path) -> io::Result<File> {
    File::options().read(true).share_mode(1).open(path)
}

impl Run {
    pub(super) fn new() -> io::Result<Self> {
        let base = std::env::temp_dir();
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(io::Error::other)?
            .as_nanos();
        let dir = base.join(format!(
            "r1b-{}-{nonce}-{}",
            std::process::id(),
            RUN.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&dir)?;
        // FILE_FLAG_BACKUP_SEMANTICS lets CreateFile open the directory itself.
        let directory = File::options()
            .read(true)
            .share_mode(3)
            .custom_flags(0x02000000)
            .open(&dir)?;
        let path = dir.join("original.html");
        let mut file = File::create_new(&path)?;
        file.write_all(sheet::sample().as_bytes())?;
        file.sync_all()?;
        drop(file);
        let original = pinned(&path)?;
        if fs::read_to_string(&path)? != sheet::sample() {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(Self {
            dir,
            _directory: directory,
            _original: original,
            last: None,
            uncertain: false,
        })
    }

    pub(super) fn directory(&self) -> &Path {
        &self.dir
    }
    #[cfg(test)]
    pub(super) fn destination(&self) -> PathBuf {
        self.dir.join("edited.html")
    }

    pub(super) fn save(&mut self, path: &Path, value: &str) -> Result<(), Failure> {
        if self.uncertain {
            return Err(Failure::Unconfirmed);
        }
        // Accept only generated names directly in this fresh trial directory.
        // Unknown existing files (including aliases and lost locks) stay protected.
        let name = path
            .file_name()
            .and_then(|v| v.to_str())
            .ok_or(Failure::Unsafe)?;
        let numbered = name
            .strip_prefix("edited-")
            .and_then(|s| s.strip_suffix(".html"))
            .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
        if (name != "edited.html" && !numbered) || path.parent() != Some(self.dir.as_path()) {
            return Err(Failure::Unsafe);
        }
        let dest = self.dir.join(name);
        let replace = self
            .last
            .as_ref()
            .is_some_and(|(previous, _)| previous == &dest);
        if !replace && dest.try_exists()? {
            return Err(Failure::Unsafe);
        }
        let original = self.dir.join("original.html");
        let raw = fs::read_to_string(&original)?;
        let bytes = sheet::patch(&raw, value).map_err(|_| Failure::Invalid)?;
        let tmp = self.dir.join("writing.tmp");
        let mut file = OpenOptions::new()
            .create_new(true)
            .write(true)
            .read(true)
            .share_mode(1)
            .open(&tmp)?;
        let prepare = (|| -> Result<(), Failure> {
            file.write_all(bytes.as_bytes())?;
            file.flush()?;
            file.sync_all()?;
            let check = fs::read_to_string(&tmp)?;
            if check != bytes
                || sheet::reload(&check).as_deref().ok() != Some(value)
                || fs::read_to_string(&original)? != raw
            {
                return Err(Failure::Invalid);
            }
            Ok(())
        })();
        drop(file);
        let publish = prepare.and_then(|()| {
            if replace {
                drop(self.last.take());
                if let Err(e) = fs::rename(&tmp, &dest) {
                    // Never assume a freshly reopened file is the one the OS confirmed.
                    // The caller can retry under an unused numbered name.
                    return Err(e.into());
                }
            } else {
                // Atomic create-if-absent. A racing file must never be replaced.
                fs::hard_link(&tmp, &dest)?;
            }
            Ok(())
        });
        if !replace || publish.is_err() {
            let _ = fs::remove_file(&tmp);
        }
        publish?;
        self.uncertain = true;
        let saved = pinned(&dest).map_err(|_| Failure::Unconfirmed)?;
        let check = fs::read_to_string(&dest).map_err(|_| Failure::Unconfirmed)?;
        if check != bytes || sheet::reload(&check).as_deref().ok() != Some(value) {
            return Err(Failure::Unconfirmed);
        }
        self.last = Some((dest, saved));
        self.uncertain = false;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "uses the existing local Python reference environment and pinned Git archive"]
    fn compare_v230() {
        let mut run = Run::new().unwrap();
        let original = run.dir.join("original.html");
        let before = fs::read(&original).unwrap();
        let value = "日本語か\u{3099}𠮷\u{e0100}🙂\r\n</script>&\"\\\t\r末尾".to_owned()
            + &"長文".repeat(2048);
        run.save(&run.destination(), &value).unwrap();
        assert_eq!(fs::read(original).unwrap(), before);
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let status =
            std::process::Command::new(root.join("work/python-reference/Scripts/python.exe"))
                .args(["-I", "-B"])
                .arg(root.join("experiments/r1b/compare.py"))
                .arg(&run.dir)
                .status()
                .unwrap();
        assert!(status.success());
    }
    #[test]
    fn unknown_destination_cannot_be_overwritten_but_a_fresh_name_allows_retry() {
        let mut run = Run::new().unwrap();
        let output = run.destination();
        run.save(&output, "前").unwrap();
        // Model the lost handle after the OS denied both replace and reopen.
        drop(run.last.take());
        assert!(run.save(&output, "後").is_err());
        let retry = run.dir.join("edited-2.html");
        run.save(&retry, "後").unwrap();
        assert_eq!(
            sheet::reload(&fs::read_to_string(output).unwrap()).unwrap(),
            "前"
        );
        assert_eq!(
            sheet::reload(&fs::read_to_string(retry).unwrap()).unwrap(),
            "後"
        );
    }

    #[test]
    fn only_our_separate_output_can_be_published() {
        let mut run = Run::new().unwrap();
        let original = run.dir.join("original.html");
        let output = run.destination();
        assert!(run.save(&original, "bad").is_err());
        fs::hard_link(&original, &output).unwrap();
        assert!(run.save(&output, "bad").is_err());
        drop(run);
        let mut run = Run::new().unwrap();
        let output = run.destination();
        let source = run.dir.join("original.html");
        run.save(&output, "一").unwrap();
        run.save(&output, "二").unwrap();
        assert_eq!(
            sheet::reload(&fs::read_to_string(&output).unwrap()).unwrap(),
            "二"
        );
        assert_eq!(fs::read_to_string(original).unwrap(), sheet::sample());
        assert_eq!(fs::read_to_string(source).unwrap(), sheet::sample());
    }
}
