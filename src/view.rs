use crate::IndexType;
use std::marker::PhantomData;

/// Read access to a particular type inside a flat buffer
pub struct View<'a, T: Copy> {
    pub(crate) buffer: &'a [u8],
    phantom: PhantomData<T>,
}

impl<'a, T: Copy> Clone for View<'a, T> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<'a, T: Copy> Copy for View<'a, T> {}

impl<'a, T: Copy> View<'a, T> {
    pub fn new(buffer: &'a [u8]) -> Self {
        Self {
            buffer,
            phantom: PhantomData,
        }
    }
    /// size in bytes, including everything the value points to
    pub fn len(&self) -> usize {
        self.buffer.len()
    }
    /// start of the value
    pub fn as_ptr(&self) -> *const u8 {
        self.buffer.as_ptr()
    }
    /// access a field of a record at `offset`, used by generated code
    pub fn field<U: Copy>(&self, offset: usize) -> View<'a, U> {
        View::new(&self.buffer[offset..])
    }
    /// number of the case of a variant, stored as an `IDX`, used by generated code
    pub fn discriminant<IDX: IndexType>(&self) -> usize {
        IDX::read(self.buffer)
    }
}

pub trait Visit<ELEM> {
    fn visit<F: FnMut(ELEM)>(&self, f: F);
}
