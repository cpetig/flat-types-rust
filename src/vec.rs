use super::writer::Fill;
use super::{Checker, Creator, Error, Flat, IndexType, Plain, View};
use std::fmt::Debug;
use std::marker::PhantomData;
use std::mem::{align_of, size_of};

/// Vector inside a flat buffer
#[derive(Copy, Clone)]
#[repr(C)]
#[allow(dead_code)]
pub struct Vec<T, IDX: Copy> {
    delta: IDX,
    length: IDX,
    phantom: PhantomData<T>,
}

impl<'a, T: Copy, IDX: IndexType + Copy> View<'a, Vec<T, IDX>> {
    /// number of elements ([`View::len`] is the size in bytes)
    pub fn count(&self) -> usize {
        IDX::read(&self.buffer[size_of::<IDX>()..])
    }

    /// everything from the first element on
    fn elements(&self) -> &'a [u8] {
        if self.count() == 0 {
            // nothing to locate: C and C++ leave the offset of an empty list at zero
            return &[];
        }
        &self.buffer[IDX::read(self.buffer)..]
    }

    pub fn get(&self, index: usize) -> Option<View<'a, T>> {
        (index < self.count()).then(|| View::new(&self.elements()[index * size_of::<T>()..]))
    }

    pub fn iter(&self) -> impl ExactSizeIterator<Item = View<'a, T>> + use<'a, T, IDX> {
        let elements = self.elements();
        (0..self.count()).map(move |i| View::new(&elements[i * size_of::<T>()..]))
    }

    /// Direct access to the elements. `None` if they aren't aligned in memory (can't happen for
    /// data written by [`Creator`] and mapped at a page boundary) or on big endian machines.
    pub fn as_slice(&self) -> Option<&'a [T]>
    where
        T: Plain,
    {
        let count = self.count();
        if count == 0 {
            return Some(&[]);
        }
        let bytes = &self.elements()[..count.checked_mul(size_of::<T>())?];
        if cfg!(target_endian = "big") || bytes.as_ptr() as usize % align_of::<T>() != 0 {
            return None;
        }
        // Safety: in bounds and aligned (checked above), any bit pattern is valid (`Plain`)
        Some(unsafe { std::slice::from_raw_parts(bytes.as_ptr().cast(), count) })
    }
}

impl<T: Flat> Flat for Vec<T, u32> {
    fn check(view: View<'_, Self>, checker: &mut Checker) -> bool {
        let offset = u32::read(view.buffer);
        let (size, align) = (size_of::<T>(), align_of::<T>());
        checker.elements(view.buffer, 8, offset, view.count(), size, align)
            && (T::ALWAYS_VALID || view.iter().all(|element| checker.nested(element)))
    }
    fn schema(out: &mut std::vec::Vec<u8>) {
        out.push(crate::schema::LIST);
        T::schema(out);
    }
}

impl<'a, T: Copy, IDX: IndexType + Copy> Debug for View<'a, Vec<T, IDX>>
where
    View<'a, T>: Debug,
{
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_list().entries(self.iter()).finish()
    }
}

impl<'a, T: Copy, IDX: IndexType + Copy> super::view::Visit<View<'a, T>> for View<'a, Vec<T, IDX>> {
    fn visit<F: FnMut(View<'a, T>)>(&self, f: F) {
        self.iter().for_each(f)
    }
}

impl<'a, T: Copy, IDX: IndexType + Copy> Creator<'a, Vec<T, IDX>> {
    /// Create all `count` elements in place, `f` gets them as a zero initialized slice
    pub fn fill_slice(
        mut self,
        count: usize,
        f: impl FnOnce(&mut [T]),
    ) -> Result<View<'a, Vec<T, IDX>>, Error>
    where
        T: Plain,
    {
        self.allocate(count)?;
        let start = IDX::read(self.buffer);
        let bytes = &mut self.buffer[start..][..count * size_of::<T>()];
        bytes.fill(0);
        // Safety: in bounds, aligned by `reserve`, any bit pattern is valid (`Plain`)
        let slice =
            unsafe { std::slice::from_raw_parts_mut(bytes.as_mut_ptr().cast::<T>(), count) };
        f(slice);
        if cfg!(target_endian = "big") {
            bytes
                .chunks_exact_mut(size_of::<T>())
                .for_each(|element| element.reverse());
        }
        self.valid_elements = count;
        self.finish()
    }

    /// copy all elements from a slice
    pub fn copy_from_slice(self, values: &[T]) -> Result<View<'a, Vec<T, IDX>>, Error>
    where
        T: Plain,
    {
        self.fill_slice(values.len(), |dest| dest.copy_from_slice(values))
    }
}

impl<'a: 'short, 'short, T: Copy, IDX: IndexType + Copy> Fill<'a, 'short, Vec<T, IDX>, T>
    for Creator<'a, Vec<T, IDX>>
{
    fn allocate(&mut self, size: usize) -> Result<(), crate::Error> {
        if self.valid_elements != 0 {
            return Err(Error::BufferBusy);
        }
        let data_pos = self.reserve::<T>(size)?;
        IDX::write(self.buffer, data_pos)?;
        IDX::write(&mut self.buffer[size_of::<IDX>()..], size)?;
        Ok(())
    }

    fn finish(self) -> Result<View<'a, Vec<T, IDX>>, crate::Error> {
        if self.current_end > self.buffer.len() {
            return Err(Error::BufferTooSmall);
        }
        // cache this?
        let alloc_size = IDX::read(&self.buffer[size_of::<IDX>()..]);
        if self.valid_elements != alloc_size {
            return Err(Error::AllocationTooLarge(self.valid_elements, alloc_size));
        }
        Ok(View::new(&self.buffer[..self.current_end]))
    }

    fn push<
        'slf: 'short,
        F: FnOnce(Creator<'short, T>) -> Result<View<'short, T>, crate::Error>,
    >(
        &'slf mut self,
        f: F,
    ) -> Result<(), crate::Error> {
        // cache this?
        let alloc_size = IDX::read(&self.buffer[size_of::<IDX>()..]);
        if self.valid_elements >= alloc_size {
            return Err(Error::AllocationTooSmall(alloc_size));
        }
        let start = IDX::read(self.buffer) + self.valid_elements * size_of::<T>();
        self.valid_elements += 1;
        self.nested(start, f)
    }
}
