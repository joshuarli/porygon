#[path = "avalanche/rolls.rs"]
mod rolls;

use std::ffi::{CStr, c_char};

/// Returns the ordinary maximum in the high 16 bits and the critical
/// maximum in the low 16 bits, or -1 if the donor cannot compute both.
///
/// # Safety
/// Non-null inputs must point to immutable NUL-terminated byte strings valid
/// throughout the call. The state is serialized by pinned poke-engine.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn porygon_avalanche(side: u8, hit: *const c_char, state: *const c_char) -> i32 {
    let actor = match side {
        1 => rolls::Actor::User,
        2 => rolls::Actor::Opponent,
        _ => return -1,
    };
    if hit.is_null() || state.is_null() { return -1; }
    // SAFETY: the caller keeps both C strings alive and immutable during the call.
    let (hit, state) = unsafe { (CStr::from_ptr(hit), CStr::from_ptr(state)) };
    let (Ok(hit), Ok(state)) = (hit.to_str(), state.to_str()) else { return -1 };
    let Ok(Ok([normal, critical])) = std::panic::catch_unwind(|| rolls::calculate(actor, hit, state))
        else { return -1 };
    if normal < 0 || critical < 0 { return -1; }
    (i32::from(normal) << 16) | i32::from(critical)
}
