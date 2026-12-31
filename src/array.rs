//! `list<T, N>`: a fixed number of elements, stored in place
use crate::{schema, Assign, Checker, Creator, Error, Flat, Plain, View};
use std::fmt::Debug;
use std::mem::{align_of, size_of};

impl<'a, T: Copy, const N: usize> View<'a, [T; N]> {
    pub fn get(&self, index: usize) -> Option<View<'a, T>> {
        (index < N).then(|| self.field(index * size_of::<T>()))
    }

    pub fn iter(&self) -> impl ExactSizeIterator<Item = View<'a, T>> + use<'a, T, N> {
        let buffer = self.buffer;
        (0..N).map(move |i| View::new(&buffer[i * size_of::<T>()..]))
    }

    /// Direct access to the elements. `None` if they aren't aligned in memory (can't happen for
    /// data written by [`Creator`] and mapped at a page boundary) or on big endian machines.
    pub fn as_array(&self) -> Option<&'a [T; N]>
    where
        T: Plain,
    {
        let bytes = &self.buffer[..size_of::<[T; N]>()];
        if cfg!(target_endian = "big") || bytes.as_ptr() as usize % align_of::<T>() != 0 {
            return None;
        }
        // Safety: in bounds and aligned (checked above), any bit pattern is valid (`Plain`)
        Some(unsafe { &*bytes.as_ptr().cast() })
    }
}

impl<T: Flat, const N: usize> Flat for [T; N] {
    const ALWAYS_VALID: bool = T::ALWAYS_VALID;
    fn check(view: View<'_, Self>, checker: &mut Checker) -> bool {
        view.iter().all(|element| checker.nested(element))
    }
    fn schema(out: &mut Vec<u8>) {
        out.push(schema::ARRAY);
        T::schema(out);
        schema::write_number(out, N);
    }
}

impl<'a, T: Copy, const N: usize> Debug for View<'a, [T; N]>
where
    View<'a, T>: Debug,
{
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_list().entries(self.iter()).finish()
    }
}

/// Create the elements in place, in order
impl<'a, T: Copy, const N: usize> Creator<'a, [T; N]> {
    /// in place construct another element
    pub fn push<'s>(
        &'s mut self,
        f: impl FnOnce(Creator<'s, T>) -> Result<View<'s, T>, Error>,
    ) -> Result<(), Error> {
        if self.valid_elements >= N {
            return Err(Error::AllocationTooSmall(N));
        }
        let start = self.valid_elements * size_of::<T>();
        self.valid_elements += 1;
        self.nested(start, f)
    }

    /// All elements have to be there
    pub fn finish(self) -> Result<View<'a, [T; N]>, Error> {
        if self.current_end > self.buffer.len() {
            return Err(Error::BufferTooSmall);
        }
        if self.valid_elements != N {
            return Err(Error::AllocationTooLarge(self.valid_elements, N));
        }
        Ok(View::new(&self.buffer[..self.current_end]))
    }
}

impl<'a, T: Plain, const N: usize> Assign<'a, [T; N], [T; N]> for Creator<'a, [T; N]>
where
    for<'s> Creator<'s, T>: Assign<'s, T, T>,
{
    /// copy all elements
    fn set(mut self, values: [T; N]) -> Result<View<'a, [T; N]>, Error> {
        for value in values {
            self.push(|w| w.set(value))?;
        }
        self.finish()
    }
}
