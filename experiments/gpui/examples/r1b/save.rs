//! Only freshly generated local trials. No user-supplied input files.
use super::sheet;
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Seek, Write},
    os::windows::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

static RUN: AtomicU64 = AtomicU64::new(0);
#[cfg(test)]
#[derive(Clone, Copy, PartialEq)]
enum Fault {
    Full,
    Before,
    After,
}

pub(super) struct Run {
    #[cfg(test)]
    fault: Option<Fault>,
    dir: PathBuf,
    // Sharing read access only pins the original against writes and renames
    // through aliases. Keep the previous output pinned through the next dialog.
    _original: File,
    _directory: File,
    last: Option<(PathBuf, File)>,
    // Independent of the pinned handle, which a failed replacement may release.
    baseline: String,
    uncertain: bool,
    drafts: [File; 2],
    revision: u64,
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
            Self::Io(e) if e.kind() == io::ErrorKind::PermissionDenied => {
                "保存先が使用中か、書き込む権限がありません。閉じてから未使用の別名を選んでください。"
            }
            Self::Io(_) => "保存できません。保存先の権限と空き容量を確認してください。",
        }
    }
}

pub(super) fn setup_message(cause: io::ErrorKind) -> &'static str {
    match cause {
        io::ErrorKind::StorageFull => {
            "試験用ファイルの空き容量が不足しています。容量を確保してから起動し直してください。"
        }
        io::ErrorKind::PermissionDenied => {
            "試験用フォルダーに書き込めません。権限を確認してから起動し直してください。"
        }
        _ => "試験用ファイルを確認できません。試験用フォルダーを確認してから起動し直してください。",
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
        let draft = |name: &str| {
            File::options()
                .create_new(true)
                .write(true)
                .share_mode(1)
                .open(dir.join(name))
        };
        let drafts = [draft("draft-a.txt")?, draft("draft-b.txt")?];
        Ok(Self {
            drafts,
            revision: 0,
            dir,
            _directory: directory,
            _original: original,
            #[cfg(test)]
            fault: None,
            last: None,
            baseline: super::trial::SAMPLE.to_owned(),
            uncertain: false,
        })
    }

    // An interrupted write must leave the previous confirmed edit readable.
    // The launcher checks the declared byte length before recommending a slot.
    pub(super) fn checkpoint(&mut self, value: &str) -> io::Result<()> {
        if value.len() > sheet::MAX_BYTES {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let next = self
            .revision
            .checked_add(1)
            .ok_or(io::ErrorKind::InvalidData)?;
        let file = &mut self.drafts[(self.revision % 2) as usize];
        file.rewind()?;
        file.set_len(0)?;
        writeln!(file, "{next} {}", value.len())?;
        file.write_all(value.as_bytes())?;
        file.flush()?;
        file.sync_all()?;
        self.revision = next;
        Ok(())
    }

    pub(super) fn directory(&self) -> &Path {
        &self.dir
    }
    #[cfg(test)]
    pub(super) fn destination(&self) -> PathBuf {
        self.dir.join("edited.html")
    }

    pub(super) fn baseline(&self) -> &str {
        &self.baseline
    }

    pub(super) fn is_uncertain(&self) -> bool {
        self.uncertain
    }

    #[cfg(test)]
    pub(super) fn inject_after_fault(&mut self) {
        self.fault = Some(Fault::After);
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
            #[cfg(test)]
            if self.fault == Some(Fault::Full) {
                return Err(io::Error::from(io::ErrorKind::StorageFull).into());
            }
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
            #[cfg(test)]
            if self.fault == Some(Fault::Before) {
                return Err(io::Error::from(io::ErrorKind::PermissionDenied).into());
            }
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
        #[cfg(test)]
        if self.fault == Some(Fault::After) {
            return Err(Failure::Unconfirmed);
        }
        let saved = pinned(&dest).map_err(|_| Failure::Unconfirmed)?;
        let check = fs::read_to_string(&dest).map_err(|_| Failure::Unconfirmed)?;
        if check != bytes || sheet::reload(&check).as_deref().ok() != Some(value) {
            return Err(Failure::Unconfirmed);
        }
        self.last = Some((dest, saved));
        value.clone_into(&mut self.baseline);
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
    fn only_verified_saves_advance_the_close_baseline() {
        let mut run = Run::new().unwrap();
        let original = run.directory().join("original.html");
        let output = run.destination();
        let initial = super::super::trial::SAMPLE;
        assert_eq!(run.baseline(), initial);
        run.save(&output, initial).unwrap();
        assert_eq!(fs::read(&output).unwrap(), sheet::sample().as_bytes());
        run.checkpoint("未保存").unwrap();
        assert_eq!(run.baseline(), initial);
        run.save(&output, "保存済み").unwrap();
        assert_eq!(run.baseline(), "保存済み");
        assert!(!run.is_uncertain());
        assert!(run.save(&original, "失敗").is_err());
        assert_eq!(run.baseline(), "保存済み");
        assert!(!run.is_uncertain());
        run.fault = Some(Fault::After);
        assert!(matches!(
            run.save(&output, "結果不明"),
            Err(Failure::Unconfirmed)
        ));
        assert!(run.is_uncertain());
        assert_eq!(run.baseline(), "保存済み");
        assert!(matches!(
            run.save(&output, "再試行"),
            Err(Failure::Unconfirmed)
        ));
        assert!(run.is_uncertain());
        assert_eq!(fs::read(original).unwrap(), sheet::sample().as_bytes());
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
#[cfg(test)]
mod faults {
    use super::*;
    #[test]
    fn initialization_failure_explains_how_to_retry() {
        use io::ErrorKind::*;
        for (cause, detail) in [
            (StorageFull, "空き容量"),
            (PermissionDenied, "権限"),
            (InvalidData, "確認できません"),
        ] {
            let message = setup_message(cause);
            assert!(message.contains(detail) && message.contains("起動"));
        }
    }
    #[test]
    fn incomplete_or_oversized_snapshot_keeps_previous_text() {
        let mut run = Run::new().unwrap();
        run.checkpoint("最初").unwrap();
        run.checkpoint("未保存🙂").unwrap();
        assert!(run.checkpoint(&"x".repeat(sheet::MAX_BYTES + 1)).is_err());
        run.drafts[0].set_len(0).unwrap();
        let path = run.dir.join("draft-b.txt");
        drop(run);
        assert_eq!(fs::read_to_string(path).unwrap(), "2 13\n未保存🙂");
    }
    #[test]
    fn before_and_after_publication_have_different_retry_rules() {
        for fault in [Fault::Full, Fault::Before, Fault::After] {
            let mut run = Run::new().unwrap();
            let dest = run.destination();
            run.save(&dest, "前").unwrap();
            run.fault = Some(fault);
            let failed = run.save(&dest, "後").unwrap_err();
            if fault == Fault::Full {
                assert!(failed.message().contains("空き容量"));
            }
            assert!(!run.dir.join("writing.tmp").exists());
            assert_eq!(
                fs::read_to_string(run.dir.join("original.html")).unwrap(),
                sheet::sample()
            );
            let got = sheet::reload(&fs::read_to_string(&dest).unwrap()).unwrap();
            run.fault = None;
            if fault == Fault::After {
                assert_eq!(got, "後");
                assert!(matches!(failed, Failure::Unconfirmed));
                assert!(matches!(
                    run.save(&dest, "再試行"),
                    Err(Failure::Unconfirmed)
                ));
            } else {
                assert_eq!(got, "前");
                run.save(&dest, "後").unwrap();
            }
        }
    }
    #[test]
    fn locked_output_survives_then_retry_with_a_new_name() {
        let mut run = Run::new().unwrap();
        let dest = run.destination();
        run.save(&dest, "前").unwrap();
        let lock = pinned(&dest).unwrap();
        let error = run.save(&dest, "後").unwrap_err();
        assert!(error.message().contains("使用中"), "{error:?}");
        drop(lock);
        assert_eq!(
            sheet::reload(&fs::read_to_string(dest).unwrap()).unwrap(),
            "前"
        );
        let retry = run.dir.join("edited-2.html");
        run.save(&retry, "後").unwrap();
        assert_eq!(
            sheet::reload(&fs::read_to_string(retry).unwrap()).unwrap(),
            "後"
        );
        assert_eq!(
            fs::read_to_string(run.dir.join("original.html")).unwrap(),
            sheet::sample()
        );
    }

    struct BenchCsvRow<'a> {
        series: &'a str,
        run: usize,
        warmup: bool,
        input_bytes: usize,
        ms: f64,
        ok: bool,
        reason: &'a str,
    }

    fn append_bench_row(path: &Path, row: &BenchCsvRow<'_>) -> io::Result<()> {
        let mut file = OpenOptions::new().create(true).append(true).open(path)?;
        if file.metadata()?.len() == 0 {
            writeln!(file, "series,run,warmup,input_bytes,ms,ok,failure_reason")?;
        }
        writeln!(
            file,
            "{},{},{},{},{:.4},{},{}",
            row.series, row.run, row.warmup, row.input_bytes, row.ms, row.ok, row.reason
        )?;
        file.flush()?;
        Ok(())
    }

    #[test]
    fn bench_csv_appends_incrementally_without_duplicate_header_and_reports_errors() {
        let dir = std::env::temp_dir().join(format!(
            "r1b-csv-test-{}-{}",
            std::process::id(),
            RUN.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&dir).unwrap();
        let csv = dir.join("bench.csv");
        append_bench_row(
            &csv,
            &BenchCsvRow {
                series: "checkpoint_30B",
                run: 0,
                warmup: true,
                input_bytes: 30,
                ms: 0.5,
                ok: true,
                reason: "",
            },
        )
        .unwrap();
        append_bench_row(
            &csv,
            &BenchCsvRow {
                series: "checkpoint_30B",
                run: 1,
                warmup: false,
                input_bytes: 30,
                ms: 0.4,
                ok: true,
                reason: "",
            },
        )
        .unwrap();
        let content = fs::read_to_string(&csv).unwrap();
        let lines: Vec<&str> = content.lines().collect();
        assert_eq!(lines.len(), 3);
        assert_eq!(
            lines[0],
            "series,run,warmup,input_bytes,ms,ok,failure_reason"
        );
        assert!(lines[1].starts_with("checkpoint_30B,0,true,30,"));
        assert!(lines[2].starts_with("checkpoint_30B,1,false,30,"));
        // Unwritable path (pointing at existing directory) must return Err.
        assert!(
            append_bench_row(
                &dir,
                &BenchCsvRow {
                    series: "checkpoint_30B",
                    run: 2,
                    warmup: false,
                    input_bytes: 30,
                    ms: 0.4,
                    ok: true,
                    reason: "",
                },
            )
            .is_err()
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    #[ignore = "stage 8 performance measurement"]
    fn bench_checkpoint_and_save() {
        use std::time::Instant;
        const RUNS: usize = 30;
        fn stats(mut vals: Vec<f64>) -> (f64, f64, f64, f64) {
            vals.sort_by(|a, b| a.total_cmp(b));
            let n = vals.len();
            let med = if n % 2 == 1 {
                vals[n / 2]
            } else {
                (vals[n / 2 - 1] + vals[n / 2]) / 2.0
            };
            let p95_idx = ((0.95 * n as f64).ceil() as usize)
                .saturating_sub(1)
                .min(n - 1);
            (med, vals[0], vals[n - 1], vals[p95_idx])
        }

        let csv_path = std::env::var_os("R1B_STAGE8_RUST_CSV").map(PathBuf::from);
        let record = |row: BenchCsvRow<'_>| {
            if let Some(ref path) = csv_path {
                append_bench_row(path, &row).expect("failed to append stage 8 benchmark CSV row");
            }
        };

        let mut run = Run::new().unwrap();
        for (label, bytes) in [("30B", 30usize), ("12KiB", 12_288), ("64KiB", 65_536)] {
            assert!(bytes <= sheet::MAX_BYTES);
            let payload = "a".repeat(bytes);
            let mut times = Vec::with_capacity(RUNS);
            let series = format!("checkpoint_{label}");
            for i in 0..=RUNS {
                let t0 = Instant::now();
                let res = run.checkpoint(&payload);
                let ms = t0.elapsed().as_secs_f64() * 1000.0;
                match res {
                    Ok(()) => {
                        record(BenchCsvRow {
                            series: &series,
                            run: i,
                            warmup: i == 0,
                            input_bytes: bytes,
                            ms,
                            ok: true,
                            reason: "",
                        });
                        if i > 0 {
                            times.push(ms);
                        }
                    }
                    Err(e) => {
                        let msg = e.kind().to_string();
                        record(BenchCsvRow {
                            series: &series,
                            run: i,
                            warmup: i == 0,
                            input_bytes: bytes,
                            ms,
                            ok: false,
                            reason: &msg,
                        });
                        panic!("checkpoint failed at {series} run {i}: {e}");
                    }
                }
            }
            let (med, min, max, p95) = stats(times);
            println!(
                "RUST_CHECKPOINT_{label}: count={RUNS} med={med:.3} min={min:.3} max={max:.3} p95={p95:.3}"
            );
        }

        let value = "日本語か\u{3099}𠮷\u{e0100}🙂\r\n</script>&\"\\\t\r末尾".to_owned()
            + &"長文".repeat(2048);
        let value_bytes = value.len();
        let original = run.dir.join("original.html");
        let before = fs::read(&original).unwrap();
        let mut save_times = Vec::with_capacity(RUNS);
        for i in 0..=RUNS {
            let dest = run.dir.join(format!("edited-{}.html", i + 1));
            let t0 = Instant::now();
            let res = run.save(&dest, &value);
            let ms = t0.elapsed().as_secs_f64() * 1000.0;
            match res {
                Ok(()) => {
                    record(BenchCsvRow {
                        series: "save_1field",
                        run: i,
                        warmup: i == 0,
                        input_bytes: value_bytes,
                        ms,
                        ok: true,
                        reason: "",
                    });
                    if i > 0 {
                        save_times.push(ms);
                    }
                }
                Err(e) => {
                    record(BenchCsvRow {
                        series: "save_1field",
                        run: i,
                        warmup: i == 0,
                        input_bytes: value_bytes,
                        ms,
                        ok: false,
                        reason: e.message(),
                    });
                    panic!("save failed at run {i}: {e:?}");
                }
            }
            assert_eq!(
                sheet::reload(&fs::read_to_string(&dest).unwrap()).unwrap(),
                value
            );
        }
        assert_eq!(fs::read(&original).unwrap(), before);
        let (med, min, max, p95) = stats(save_times);
        println!(
            "RUST_SAVE_1FIELD: count={RUNS} med={med:.3} min={min:.3} max={max:.3} p95={p95:.3}"
        );
    }
}
