//! Lua 5.2 in Steam 40464. The optimizer inlined the small API functions
//! into their callers. Use the same stack operations, leaving allocation,
//! string interning, table lookup, write barriers and GC in the game's VM.
//! This implements only the indices and closure form used by LuaApi.
//!
//! Safety contract throughout: a live state on its owning thread, with stack
//! space checked by the bridge and the exact 40464 layout verified at load.
//! Never keep stack pointers across calls that can grow the stack.
#![allow(unsafe_code)]
use crate::lua::{CFunction, LuaApi, State};
use std::ffi::{c_char, c_int, c_void};
use std::ptr;
use std::sync::OnceLock;

const REGISTRY: i32 = -1_001_000;
const TOP: usize = 0x10;
const GLOBAL: usize = 0x18;
const CI: usize = 0x20;
const LIMIT: usize = 0x30;
const SLOT: usize = 16;
type P = *mut u8;

struct Vm {
    check: unsafe extern "C-unwind" fn(State, c_int, *const c_char),
    step: unsafe extern "C-unwind" fn(State),
    string: unsafe extern "C-unwind" fn(State, *const c_char, usize) -> P,
    table: unsafe extern "C-unwind" fn(State) -> P,
    resize: unsafe extern "C-unwind" fn(State, P, u32, u32),
    lookup: unsafe extern "C-unwind" fn(P, P) -> P,
    next: unsafe extern "C-unwind" fn(State, P, P) -> c_int,
}
static VM: OnceLock<Vm> = OnceLock::new();
fn vm() -> &'static Vm {
    VM.get()
        .expect("only installed 40464 Lua callbacks can run")
}

// All pointer fields below are naturally aligned on x64.
unsafe fn field(p: P, offset: usize) -> P {
    unsafe { p.add(offset).cast::<P>().read() }
}
unsafe fn top(l: State) -> P {
    unsafe { field(l.cast(), TOP) }
}
unsafe fn move_top(l: State, p: P) {
    unsafe { l.cast::<u8>().add(TOP).cast::<P>().write(p) }
}
unsafe fn base(l: State) -> P {
    unsafe { field(field(l.cast(), CI), 0).add(SLOT) }
}
unsafe fn slot(l: State, i: i32) -> P {
    unsafe {
        if i == REGISTRY {
            return field(l.cast(), GLOBAL).add(0x40);
        }
        let t = top(l);
        let b = base(l);
        let n = (t as usize - b as usize) / SLOT;
        let pos = if i > 0 {
            i64::from(i) - 1
        } else {
            n as i64 + i64::from(i)
        };
        if pos < 0 || pos >= n as i64 {
            ptr::null_mut()
        } else {
            b.add(pos as usize * SLOT)
        }
    }
}
unsafe fn tag(p: P) -> i32 {
    unsafe { p.add(8).cast::<i32>().read() & 15 }
}
unsafe fn push(l: State, bits: u64, kind: i32) {
    unsafe {
        let t = top(l);
        t.cast::<u64>().write(bits);
        t.add(8).cast::<i32>().write(kind);
        move_top(l, t.add(SLOT));
    }
}
unsafe extern "C-unwind" fn gettop(l: State) -> i32 {
    unsafe { ((top(l) as usize - base(l) as usize) / SLOT) as i32 }
}
unsafe extern "C-unwind" fn checkstack(l: State, n: i32) -> i32 {
    if !(0..=1_000_000).contains(&n) {
        return 0;
    }
    unsafe {
        let t = top(l) as usize;
        let limit = field(l.cast(), LIMIT) as usize;
        let needed = t + n as usize * SLOT;
        if needed >= limit {
            // The game's luaL_checkstack includes a further 20 slots.
            if t.saturating_sub(field(l.cast(), 0x38) as usize) / SLOT + n as usize + 25 > 1_000_000
            {
                return 0;
            }
            (vm().check)(l, n, ptr::null());
        } else {
            let frame = field(l.cast(), CI);
            if (field(frame, 8) as usize) < needed {
                frame
                    .add(8)
                    .cast::<P>()
                    .write(top(l).add(n as usize * SLOT));
            }
        }
        1
    }
}
unsafe extern "C-unwind" fn type_of(l: State, i: i32) -> i32 {
    unsafe {
        let p = slot(l, i);
        if p.is_null() { -1 } else { tag(p) }
    }
}
// Every caller of tonumberx in the bridge accepts numbers only. The
// compiler kept lua_tounsignedx, which has a different return ABI.
unsafe extern "C-unwind" fn tonumberx(l: State, i: i32, ok: *mut i32) -> f64 {
    unsafe {
        let p = slot(l, i);
        let numeric = !p.is_null() && tag(p) == 3;
        if !ok.is_null() {
            ok.write(i32::from(numeric));
        }
        if numeric { p.cast::<f64>().read() } else { 0.0 }
    }
}
unsafe extern "C-unwind" fn toboolean(l: State, i: i32) -> i32 {
    unsafe {
        let p = slot(l, i);
        if p.is_null() {
            return 0;
        }
        match tag(p) {
            0 => 0,
            1 => i32::from(p.cast::<i32>().read() != 0),
            _ => 1,
        }
    }
}
unsafe extern "C-unwind" fn touserdata(l: State, i: i32) -> *mut c_void {
    unsafe {
        let p = slot(l, i);
        if p.is_null() {
            return ptr::null_mut();
        }
        match tag(p) {
            2 => field(p, 0).cast(),
            7 => field(p, 0).add(0x28).cast(),
            _ => ptr::null_mut(),
        }
    }
}
unsafe extern "C-unwind" fn pushvalue(l: State, i: i32) {
    unsafe {
        let p = slot(l, i);
        if p.is_null() {
            return pushnil(l);
        }
        let dest = top(l);
        ptr::copy_nonoverlapping(p, dest, 12);
        move_top(l, dest.add(SLOT));
    }
}
unsafe extern "C-unwind" fn pushnil(l: State) {
    unsafe { push(l, 0, 0) }
}
unsafe extern "C-unwind" fn pushboolean(l: State, b: i32) {
    unsafe { push(l, u64::from(b != 0), 1) }
}
unsafe extern "C-unwind" fn pushnumber(l: State, n: f64) {
    unsafe { push(l, n.to_bits(), 3) }
}
unsafe extern "C-unwind" fn pushcclosure(l: State, cb: CFunction, n: i32) {
    // All bridge callbacks are light C functions (no upvalues).
    unsafe {
        if n == 0 {
            push(l, cb as usize as u64, 0x16)
        } else {
            pushnil(l)
        }
    }
}
unsafe fn collect(l: State) {
    unsafe {
        let g = field(l.cast(), GLOBAL);
        if g.add(0x18).cast::<i64>().read() > 0 && g.add(0x57).read() != 0 {
            (vm().step)(l)
        }
    }
}
pub(crate) unsafe extern "C-unwind" fn pushlstring(
    l: State,
    s: *const c_char,
    n: usize,
) -> *const c_char {
    unsafe {
        collect(l);
        let data = (vm().string)(l, s, n);
        push(l, data as u64, i32::from(data.add(8).read()) | 0x40);
        data.add(0x18).cast()
    }
}
unsafe extern "C-unwind" fn createtable(l: State, array: i32, records: i32) {
    unsafe {
        collect(l);
        let data = (vm().table)(l);
        // Root the new table before resizing can allocate.
        push(l, data as u64, 0x45);
        if array > 0 || records > 0 {
            (vm().resize)(l, data, array.max(0) as u32, records.max(0) as u32)
        }
    }
}
unsafe extern "C-unwind" fn rawget(l: State, i: i32) {
    unsafe {
        let key = top(l).sub(SLOT);
        let value = (vm().lookup)(field(slot(l, i), 0), key);
        ptr::copy(value, key, 12);
    }
}
unsafe extern "C-unwind" fn next(l: State, i: i32) -> i32 {
    unsafe {
        let key = top(l).sub(SLOT);
        let more = (vm().next)(l, field(slot(l, i), 0), key);
        move_top(l, if more != 0 { key.add(2 * SLOT) } else { key });
        more
    }
}

/// # Safety
/// All targets are from the verified running 40464 image, before Lua runs.
#[allow(clippy::missing_transmute_annotations)]
pub unsafe fn resolve(at: &dyn Fn(&str) -> Result<usize, String>) -> Result<LuaApi, String> {
    macro_rules! function {
        ($name:literal) => {{
            let address = at($name)?;
            unsafe { std::mem::transmute::<usize, _>(address) }
        }};
    }
    let api = LuaApi {
        gettop,
        settop: function!("lua_settop"),
        checkstack,
        pushvalue,
        type_of,
        toboolean,
        tonumberx,
        tolstring: function!("lua_tolstring"),
        touserdata: Some(touserdata),
        next,
        pushnil,
        pushnumber,
        pushboolean,
        pushlstring,
        pushcclosure,
        createtable,
        rawget,
        rawset: function!("lua_rawset"),
        rawgeti: function!("lua_rawgeti"),
        globals: crate::lua::LUA52_GLOBALS,
    };
    let vm = Vm {
        check: function!("luaL_checkstack"),
        step: function!("luaC_step"),
        string: function!("luaS_newlstr"),
        table: function!("luaH_new"),
        resize: function!("luaH_resize"),
        lookup: function!("luaH_get"),
        next: function!("luaH_next"),
    };
    VM.set(vm)
        .map_err(|_| "the 40464 Lua API was already installed")?;
    Ok(api)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_relative_indices_registry_slots_and_stack_bounds() {
        let mut state = [0usize; 10];
        let mut frame = [0usize; 2];
        let mut stack = [0usize; 32];
        let mut global = [0usize; 14];
        global[9] = 0x45;
        frame[0] = stack.as_mut_ptr() as usize;
        frame[1] = frame[0] + 16;
        state[2] = frame[1];
        state[3] = global.as_mut_ptr() as usize;
        state[4] = frame.as_mut_ptr() as usize;
        state[6] = frame[0] + 15 * 16;
        state[7] = frame[0];
        let l: State = state.as_mut_ptr().cast();
        // SAFETY: all pointers use the 40464 offsets and refer to aligned,
        // live storage above. No path here invokes an engine operation.
        unsafe {
            assert_eq!(gettop(l), 0);
            assert_eq!(type_of(l, 1), -1);
            assert_eq!(type_of(l, REGISTRY), 5);
            assert_eq!(checkstack(l, -1), 0);
            assert_eq!(checkstack(l, 1_000_001), 0);
            assert_eq!(checkstack(l, 6), 1);
            assert_eq!(frame[1], frame[0] + 7 * 16);
            pushnumber(l, -10.125);
            pushboolean(l, 0);
            pushnil(l);
            pushvalue(l, -3);
            pushboolean(l, 3);
            assert_eq!(gettop(l), 5);
            assert_eq!(type_of(l, -6), -1);
            assert_eq!(type_of(l, 6), -1);
            assert_eq!(type_of(l, 0), -1);
            assert_eq!(type_of(l, 3), 0);
            assert_eq!(toboolean(l, 2), 0);
            assert_eq!(toboolean(l, -1), 1);
            let mut ok = -1;
            assert_eq!(tonumberx(l, -2, &mut ok), -10.125);
            assert_eq!(ok, 1);
            assert_eq!(tonumberx(l, 2, &mut ok), 0.);
            assert_eq!(ok, 0);
            assert_eq!(tonumberx(l, 1, ptr::null_mut()), -10.125);
        }
    }
}
