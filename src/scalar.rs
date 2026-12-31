//! User defined types which are stored as a small integer: `enum` and `flags`
use crate::{Assign, Checker, Creator, Error, Flat, IndexType, View};
use std::fmt::Debug;

/// An `enum` or `flags` type, implemented by generated code.
///
/// The type needs a `repr` with the size of `Raw`.
pub trait Scalar: Copy {
    /// `u8`, `u16` or `u32`
    type Raw: IndexType;
    /// `None` for an unknown case or flag
    fn from_raw(raw: u32) -> Option<Self>;
    fn into_raw(self) -> u32;
    /// see [`Flat::schema`]
    const SCHEMA: &'static [u8];
}

impl<'a, T: Scalar> View<'a, T> {
    /// read the value, panics if the buffer is too short or the value is invalid
    pub fn get(&self) -> T {
        T::from_raw(T::Raw::read(self.buffer) as u32).expect("valid value")
    }
}

impl<T: Scalar> Flat for T {
    fn check(view: View<'_, Self>, _: &mut Checker) -> bool {
        T::from_raw(T::Raw::read(view.buffer) as u32).is_some()
    }
    fn schema(out: &mut Vec<u8>) {
        out.extend(T::SCHEMA);
    }
}

impl<'a, T: Scalar + Debug> Debug for View<'a, T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.get().fmt(f)
    }
}

impl<'a, T: Scalar> Assign<'a, T, T> for Creator<'a, T> {
    fn set(self, value: T) -> Result<View<'a, T>, Error> {
        T::Raw::write(self.buffer, value.into_raw() as usize)?;
        Ok(View::new(&self.buffer[..self.current_end]))
    }
}
