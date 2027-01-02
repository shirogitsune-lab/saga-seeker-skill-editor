// One outstanding OS dialog. A change invalidates the snapshot even if
// the user subsequently edits back to the same text in the other window.
#[derive(Default)]
pub(super) struct Dialog {
    serial: u64,
    pending: Option<u64>,
    stale: bool,
}

impl Dialog {
    pub(super) fn busy(&self) -> bool {
        self.pending.is_some()
    }
    pub(super) fn begin(&mut self) -> Option<u64> {
        if self.busy() {
            return None;
        }
        self.serial = self.serial.checked_add(1)?;
        self.stale = false;
        self.pending = Some(self.serial);
        self.pending
    }
    pub(super) fn changed(&mut self) {
        self.stale = true;
    }
    pub(super) fn finish(&mut self, id: u64) -> bool {
        if self.pending != Some(id) {
            return false;
        }
        self.pending = None;
        !self.stale
    }
}

#[test]
fn a_timer_cannot_start_a_second_save_or_apply_a_late_result() {
    let mut dialog = Dialog::default();
    let first = dialog.begin().unwrap();
    assert!(dialog.begin().is_none());
    dialog.changed();
    assert!(!dialog.finish(first));
    let second = dialog.begin().unwrap();
    assert!(!dialog.finish(first));
    assert!(dialog.busy());
    assert!(dialog.finish(second));
    assert!(!dialog.finish(second));
    assert!(!dialog.busy());
}
