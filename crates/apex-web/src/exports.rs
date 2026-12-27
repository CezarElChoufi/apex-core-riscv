//! Functions that JavaScript can call.
//!
//! WebAssembly functions take and return only numbers. Text travels through
//! memory that both sides can see: JavaScript asks for a buffer and fills it
//! before a call, and finds a result at the returned address, `studio_length`
//! bytes long. A result stays valid until the next call.

use crate::studio::{measure, programs, quote};
use crate::Studio;
use std::cell::RefCell;

#[derive(Default)]
struct Shared {
    studio: Option<Studio>,
    input: Vec<u8>,
    output: Vec<u8>,
}

thread_local! {
    static SHARED: RefCell<Shared> = RefCell::default();
}

fn with<T>(f: impl FnOnce(&mut Shared) -> T) -> T {
    SHARED.with(|s| f(&mut s.borrow_mut()))
}

impl Shared {
    fn answer(&mut self, bytes: Vec<u8>) -> *const u8 {
        self.output = bytes;
        self.output.as_ptr()
    }

    fn text(&self) -> String {
        String::from_utf8_lossy(&self.input).into_owned()
    }

    /// Ask the loaded machine something. Without one, the answer is empty.
    fn ask(&mut self, f: impl FnOnce(&mut Studio) -> Vec<u8>) -> *const u8 {
        let bytes = self.studio.as_mut().map(f).unwrap_or_default();
        self.answer(bytes)
    }
}

/// Room for `length` bytes of input.
#[no_mangle]
pub extern "C" fn studio_buffer(length: usize) -> *mut u8 {
    with(|s| {
        s.input = vec![0; length];
        s.input.as_mut_ptr()
    })
}

#[no_mangle]
pub extern "C" fn studio_length() -> usize {
    with(|s| s.output.len())
}

#[no_mangle]
pub extern "C" fn studio_programs() -> *const u8 {
    with(|s| s.answer(programs().into_bytes()))
}

/// Load the program named in the buffer. Returns 1 if it exists.
#[no_mangle]
pub extern "C" fn studio_load() -> u32 {
    with(|s| {
        s.studio = Studio::new(&s.text()).ok();
        u32::from(s.studio.is_some())
    })
}

#[no_mangle]
pub extern "C" fn studio_reset() {
    with(|s| {
        s.ask(|m| {
            m.reset();
            Vec::new()
        })
    });
}

/// Run to guest time `until`, for at most `steps`. Returns a [`crate::Pause`].
/// Both are whole numbers in floating point, which JavaScript handles best.
#[no_mangle]
pub extern "C" fn studio_run(until: f64, steps: f64) -> u32 {
    let finished = crate::Pause::Finished as u32;
    with(|s| s.studio.as_mut().map_or(finished, |m| m.run(until as u64, steps as u64) as u32))
}

/// Type the bytes in the buffer on the guest's keyboard.
#[no_mangle]
pub extern "C" fn studio_type() {
    with(|s| {
        if let Some(m) = &mut s.studio {
            m.type_keys(&s.input);
        }
    });
}

#[no_mangle]
pub extern "C" fn studio_console() -> *const u8 {
    with(|s| s.ask(Studio::console))
}

#[no_mangle]
pub extern "C" fn studio_state() -> *const u8 {
    with(|s| s.ask(|m| m.state().into_bytes()))
}

#[no_mangle]
pub extern "C" fn studio_switches() -> *const u8 {
    with(|s| s.ask(|m| m.switches().into_bytes()))
}

#[no_mangle]
pub extern "C" fn studio_listing(addr: u32, count: u32) -> *const u8 {
    with(|s| s.ask(|m| m.listing(addr, count).into_bytes()))
}

#[no_mangle]
pub extern "C" fn studio_memory(addr: u32, count: u32) -> *const u8 {
    with(|s| s.ask(|m| m.memory(addr, count).to_vec()))
}

#[no_mangle]
pub extern "C" fn studio_breakpoint(addr: u32) {
    with(|s| {
        s.ask(|m| {
            m.toggle_breakpoint(addr);
            Vec::new()
        })
    });
}

/// The address named in the buffer, or -1.
#[no_mangle]
pub extern "C" fn studio_find() -> f64 {
    with(|s| {
        let text = s.text();
        s.studio.as_ref().and_then(|m| m.find(text.trim())).map_or(-1.0, f64::from)
    })
}

/// Measure as described in the buffer. The answer is a report, or
/// `{"error": "..."}`.
#[no_mangle]
pub extern "C" fn studio_measure() -> *const u8 {
    with(|s| {
        let answer = measure(&s.text());
        let json = answer.unwrap_or_else(|e| format!("{{\"error\":{}}}", quote(&e)));
        s.answer(json.into_bytes())
    })
}
