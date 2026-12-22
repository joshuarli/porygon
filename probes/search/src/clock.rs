use std::time::Duration;

pub(crate) fn read_clock(clock: libc::clockid_t) -> Option<Duration> {
    let mut ts = std::mem::MaybeUninit::uninit();
    // SAFETY: ts owns aligned, writable storage for one libc timespec.
    if unsafe { libc::clock_gettime(clock, ts.as_mut_ptr()) } != 0 { return None; }
    // SAFETY: clock_gettime initialized both fields on success.
    let time = unsafe { ts.assume_init() };
    Some(Duration::new(time.tv_sec.try_into().ok()?, time.tv_nsec.try_into().ok()?))
}
