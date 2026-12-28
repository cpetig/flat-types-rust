use super::{Error, View};
use std::marker::PhantomData;

/// Creation access to a particular type inside a flat buffer
pub struct Creator<'a, T> {
    pub(crate) buffer: &'a mut [u8],
    phantom: PhantomData<T>,
    pub(crate) current_end: usize,
    /// number of elements (list) or bitmask of the fields (record) already written
    pub(crate) valid_elements: usize,
}

pub trait Assign<'a, T, U: Copy> {
    fn set(self, value: T) -> Result<View<'a, U>, Error>;
}

pub trait Fill<'a: 'short, 'short, T: Copy, SUB: Copy> {
    // 🤔 this could also consume self and return an object which you call push and drop on?
    /// allocate elements in vector (first step)
    fn allocate(&mut self, size: usize) -> Result<(), Error>;
    /// in place construct another element
    fn push<'slf: 'short, F: FnOnce(Creator<'short, SUB>) -> Result<View<'short, SUB>, Error>>(
        &'slf mut self,
        f: F,
    ) -> Result<(), Error>;
    /// finalize
    fn finish(self) -> Result<View<'a, T>, Error>;
}

impl<'a, T: Copy> Creator<'a, T> {
    pub fn new(buffer: &'a mut [u8]) -> Self {
        Self::new_filled(buffer, core::mem::size_of::<T>())
    }
    pub fn new_filled(buffer: &'a mut [u8], current_end: usize) -> Self {
        Self {
            buffer,
            phantom: PhantomData,
            current_end,
            valid_elements: 0,
        }
    }

    /// Reserve `count` elements of type `U` behind the current end, returns their position.
    ///
    /// The position is aligned in memory, so blocks need to be mapped at an address
    /// with (at least) this alignment everywhere.
    pub(crate) fn reserve<U>(&mut self, count: usize) -> Result<usize, Error> {
        if self.current_end > self.buffer.len() {
            return Err(Error::BufferTooSmall);
        }
        let unaligned = self.buffer.as_ptr() as usize + self.current_end;
        let padding = unaligned.wrapping_neg() % core::mem::align_of::<U>();
        let start = self.current_end + padding;
        let end = count
            .checked_mul(core::mem::size_of::<U>())
            .and_then(|bytes| bytes.checked_add(start))
            .filter(|end| *end <= self.buffer.len())
            .ok_or(Error::BufferTooSmall)?;
        self.current_end = end;
        Ok(start)
    }

    /// construct a value inside of the fixed size part of this one (which starts at `start`)
    pub(crate) fn nested<'s, U: Copy>(
        &'s mut self,
        start: usize,
        f: impl FnOnce(Creator<'s, U>) -> Result<View<'s, U>, Error>,
    ) -> Result<(), Error> {
        if self.current_end > self.buffer.len() {
            return Err(Error::BufferTooSmall);
        }
        let sub_allocation = self.current_end - start;
        let sub_buffer = &mut self.buffer[start..];
        let sub_start = sub_buffer.as_ptr();
        let result = match f(Creator::new_filled(sub_buffer, sub_allocation)) {
            // refuse a view which doesn't belong to this creator
            Ok(view) if view.as_ptr() != sub_start || view.len() < sub_allocation => {
                Err(Error::InvalidValue)
            }
            Ok(view) => Ok(start + view.len()),
            Err(e) => Err(e),
        };
        // the nested value is incomplete after an error, make sure that the outer value
        // can't be finished even if the caller ignores the error
        self.current_end = *result.as_ref().unwrap_or(&usize::MAX);
        result.map(|_| ())
    }

    /// In place construct field number `index` (less than 32) of a record, located at `offset`.
    /// Used by generated code.
    pub fn field<'s, U: Copy>(
        &'s mut self,
        index: u32,
        offset: usize,
        f: impl FnOnce(Creator<'s, U>) -> Result<View<'s, U>, Error>,
    ) -> Result<(), Error> {
        let mask = 1usize << index;
        if self.valid_elements & mask != 0 {
            return Err(Error::BufferBusy);
        }
        self.valid_elements |= mask;
        self.nested(offset, f)
    }

    /// Finalize a record with `count` fields. Used by generated code.
    pub fn finish_fields(self, count: u32) -> Result<View<'a, T>, Error> {
        if self.current_end > self.buffer.len() {
            return Err(Error::BufferTooSmall);
        }
        let set = self.valid_elements.count_ones();
        if set != count {
            return Err(Error::AllocationTooLarge(set as usize, count as usize));
        }
        Ok(View::new(&self.buffer[..self.current_end]))
    }
}
