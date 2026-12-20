//! Build 40464 inlined CRendererComponent registration into the viewer.
//! Both sequences operate on a vector of non-owning renderer pointers.
//! Growth still belongs to the game, including allocation and freeing.

use super::field_after;

type Grow = unsafe extern "C-unwind" fn(usize, usize, *const usize) -> usize;

pub(super) struct Registration {
    offset: usize,
    grow: Grow,
}

fn vector_field(add: &[u8], remove: &[u8], at: usize, grow: usize) -> Option<usize> {
    let field = field_after(add, &[0x49, 0x8B, 0x8F])?;
    if !field.is_multiple_of(8)
        || add.get(..14)? != remove.get(..14)?
        || field_after(&add[7..], &[0x49, 0x8B, 0x97])? != field + 8
        || field_after(add.get(38..)?, &[0x49, 0x3B, 0x87])? != field + 16
        || field_after(add.get(50..)?, &[0x49, 0x83, 0x87])? != field + 8
        || *add.get(57)? != 8
        || field_after(remove.get(56..)?, &[0x49, 0x83, 0x87])? != field + 8
        || *remove.get(63)? != 0xF8
        || field_after(add.get(60..)?, &[0x49, 0x81, 0xC7])? != field
        || *add.get(77)? != 0xE8
    {
        return None;
    }
    let displacement = i32::from_le_bytes(add.get(78..82)?.try_into().ok()?);
    (at.checked_add(82)?
        .checked_add_signed(displacement as isize)?
        == grow)
        .then_some(field)
}

fn bounds(&[first, last, end]: &[usize; 3]) -> Option<(usize, usize)> {
    if (first | last | end) & 7 != 0 || (first == 0 && end != 0) || last > end {
        return None;
    }
    let capacity = end.checked_sub(first)? / 8;
    (capacity <= 65536).then_some((last.checked_sub(first)? / 8, capacity))
}

/// # Safety
/// Exclusive GUI-thread access to the live vector and its backing array.
/// The growth callback, if provided, is the game's verified implementation.
unsafe fn change(
    header: &mut [usize; 3],
    renderer: usize,
    insert: bool,
    grow: Option<Grow>,
) -> bool {
    let Some((used, capacity)) = bounds(header) else {
        return false;
    };
    let [first, last, _] = *header;
    if renderer == 0 {
        return false;
    }
    let base = first as *mut usize;
    let found = if used == 0 {
        None
    } else {
        // SAFETY: the live portion of the checked array. End the borrow
        // before any writes or the call that may reallocate it.
        let entries = unsafe { std::slice::from_raw_parts(base, used) };
        let found = entries.iter().position(|&p| p == renderer);
        // Detaching just one copy would leave a dangling pointer.
        if found.is_some_and(|i| entries[i + 1..].contains(&renderer)) {
            return false;
        }
        found
    };
    match (insert, found) {
        (true, None) if used == capacity => {
            let Some(grow) = grow else { return false };
            // SAFETY: as ProposalViewer calls _Emplace_reallocate with
            // the vector, old end iterator and address of its new entry.
            unsafe { grow(std::ptr::from_mut(header) as usize, last, &renderer) };
        }
        (true, None) => {
            // SAFETY: the array has a spare slot.
            unsafe { base.add(used).write(renderer) };
            header[1] += 8;
        }
        (false, Some(index)) => {
            // SAFETY: shift the suffix over the removed entry, preserving
            // the relative order of the game's own renderers.
            unsafe { std::ptr::copy(base.add(index + 1), base.add(index), used - index - 1) };
            header[1] -= 8;
        }
        _ => return false,
    }
    true
}

impl Registration {
    /// # Safety
    /// The loader resolved and checked all three locations in this build.
    #[cfg(all(windows, target_arch = "x86_64"))]
    pub(super) unsafe fn resolve(
        at: &dyn Fn(&str) -> Result<usize, String>,
    ) -> Result<Self, String> {
        let add = at(super::ADD_TARGET)?;
        let remove = at(super::REMOVE_TARGET)?;
        let grow = at(crate::build_data::native::drawing::GROW_TARGET)?;
        // SAFETY: the two matched executable signatures span these instructions.
        let (add_code, remove_code) = unsafe {
            (
                std::slice::from_raw_parts(add as *const u8, 82),
                std::slice::from_raw_parts(remove as *const u8, 64),
            )
        };
        let offset = vector_field(add_code, remove_code, add, grow)
            .ok_or("the proposal viewer's register and remove instructions do not agree")?;
        // SAFETY: the exact vector growth function, also checked at its call.
        let grow = unsafe { std::mem::transmute::<usize, Grow>(grow) };
        Ok(Self { offset, grow })
    }

    /// # Safety
    /// Live CRendererComponent on the GUI thread. All reads and writes
    /// occur synchronously with the game's own changes to its renderer list.
    pub(super) unsafe fn set(&self, view: usize, renderer: usize, insert: bool) -> bool {
        let Some(address) = view.checked_add(self.offset) else {
            return false;
        };
        if address & 7 != 0 || !crate::image::readable(address, 24) {
            return false;
        }
        // SAFETY: the validated instruction pair identifies the same list
        // in this live view. A renderer list contains three aligned pointers.
        let header = unsafe { &mut *(address as *mut [usize; 3]) };
        let Some((_, capacity)) = bounds(header) else {
            return false;
        };
        if capacity != 0 && !crate::image::readable(header[0], capacity * 8) {
            return false;
        }
        // SAFETY: the view owns the live and bounded storage. No borrowed
        // renderer pointers are kept across possible growth.
        unsafe { change(header, renderer, insert, Some(self.grow)) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn growth_receives_the_vector_end_and_address_of_the_new_pointer() {
        // A stand-in with a reserved third entry, checking the native ABI.
        unsafe extern "C-unwind" fn grow(header: usize, end: usize, new: *const usize) -> usize {
            // SAFETY: this test owns a three-entry buffer and passes
            // the third slot as the old end.
            unsafe {
                let v = &mut *(header as *mut [usize; 3]);
                assert_eq!(v[1], end);
                assert_eq!(v[2], end);
                (end as *mut usize).write(*new);
                v[1] += 8;
                v[2] += 8;
            }
            end
        }
        let mut slots = [10_usize, 20, 0];
        let first = slots.as_mut_ptr() as usize;
        let mut list = [first, first + 16, first + 16];
        // SAFETY: the stub exposes the third allocated slot.
        assert!(unsafe { change(&mut list, 30, true, Some(grow)) });
        assert_eq!(slots, [10, 20, 30]);
        assert_eq!(bounds(&list), Some((3, 3)));
    }

    #[test]
    fn inlined_operations_require_the_same_vector_and_growth_call() {
        let mut add = [0; 82];
        let mut remove = [0; 64];
        for code in [&mut add[..], &mut remove[..]] {
            code[..14].copy_from_slice(&[
                0x49, 0x8B, 0x8F, 0x88, 7, 0, 0, 0x49, 0x8B, 0x97, 0x90, 7, 0, 0,
            ]);
        }
        add[38..45].copy_from_slice(&[0x49, 0x3B, 0x87, 0x98, 7, 0, 0]);
        add[50..58].copy_from_slice(&[0x49, 0x83, 0x87, 0x90, 7, 0, 0, 8]);
        add[60..67].copy_from_slice(&[0x49, 0x81, 0xC7, 0x88, 7, 0, 0]);
        add[77] = 0xE8;
        add[78..82].copy_from_slice(&(-2_000_i32).to_le_bytes());
        remove[56..64].copy_from_slice(&[0x49, 0x83, 0x87, 0x90, 7, 0, 0, 0xF8]);
        assert_eq!(vector_field(&add, &remove, 3000, 1082), Some(0x788));
        assert_eq!(vector_field(&add, &remove, 3000, 1083), None);
        for at in [0, 3, 10, 41, 53, 57, 63, 77] {
            add[at] ^= 1;
            assert_eq!(vector_field(&add, &remove, 3000, 1082), None);
            add[at] ^= 1;
        }
        remove[59] ^= 1;
        assert_eq!(vector_field(&add, &remove, 3000, 1082), None);
        assert_eq!(vector_field(&[], &[], 0, 0), None);
    }

    #[test]
    fn renderer_slots_keep_order_and_refuse_unknown_layouts() {
        let mut slots = [10_usize, 20, 30, 0];
        let first = slots.as_mut_ptr() as usize;
        let mut list = [first, first + 24, first + 32];
        assert_eq!(bounds(&list), Some((3, 4)));
        assert_eq!(bounds(&[0, 0, 0]), Some((0, 0)));
        assert_eq!(bounds(&[0, 8, 8]), None);
        assert_eq!(bounds(&[first, first + 1, first + 32]), None);
        assert_eq!(bounds(&[first, first + 40, first + 32]), None);
        assert_eq!(bounds(&[first, first - 8, first]), None);
        assert_eq!(bounds(&[first, first, first + 8 * 65537]), None);
        assert_eq!(bounds(&[first + 1, first + 1, first + 1]), None);
        // SAFETY: the three pointers cover our live, writable slots above.
        unsafe {
            assert!(change(&mut list, 40, true, None));
            assert_eq!(slots, [10, 20, 30, 40]);
            assert!(!change(&mut list, 40, true, None));
            assert!(!change(&mut list, 50, true, None));
            assert!(!change(&mut list, 99, false, None));
            assert!(change(&mut list, 20, false, None));
            assert_eq!(&slots[..3], &[10, 30, 40]);
            assert_eq!(bounds(&list), Some((3, 4)));
            assert!(change(&mut list, 55, true, None));
            assert_eq!(slots, [10, 30, 40, 55]);
            slots[1] = 10;
            assert!(!change(&mut list, 10, false, None));
            assert_eq!(slots, [10, 10, 40, 55]);
        }
    }
}
