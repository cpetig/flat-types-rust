//! Validation of a whole buffer, so that later accesses can't fail
use crate::{Error, View};

/// A type whose contents can be checked, see [`Checker::check`]
pub trait Flat: Copy {
    /// Every bit pattern is a valid value
    const ALWAYS_VALID: bool = false;
    /// Is this a valid value, including everything it refers to? The bytes of the value itself are
    /// inside of the buffer. Use [`Checker::nested`] for the parts of a value.
    fn check(view: View<'_, Self>, checker: &mut Checker) -> bool;
    /// Append the description of this type, see [`schema`](crate::schema)
    fn schema(out: &mut Vec<u8>);
}

/// Checks values from an untrusted source.
///
/// Accessing an unchecked [`View`] is memory safe, but it can panic. Also, many lists could refer
/// to the same elements, then the time to visit all of them isn't limited by the size of the
/// buffer. So the data of different lists and strings must not overlap.
pub struct Checker {
    /// bytes which aren't used yet, this makes it impossible that everything overlaps
    budget: usize,
}

impl Checker {
    pub(crate) fn with_budget(budget: usize) -> Self {
        Checker { budget }
    }

    /// Check the value at the start of the buffer. Accessing it doesn't panic afterwards.
    pub fn check<T: Flat>(buffer: &[u8]) -> Result<View<'_, T>, Error> {
        let budget = (buffer.len().checked_sub(size_of::<T>())).ok_or(Error::InvalidValue)?;
        let view = View::new(buffer);
        let aligned = buffer.as_ptr() as usize % align_of::<T>() == 0;
        let mut checker = Checker { budget };
        if aligned && checker.nested(view) {
            Ok(view)
        } else {
            Err(Error::InvalidValue)
        }
    }

    /// Check a part of a value
    pub fn nested<T: Flat>(&mut self, view: View<'_, T>) -> bool {
        T::ALWAYS_VALID || T::check(view, self)
    }

    /// Check the location of `count` elements at `offset`, `header` is the size of the list itself
    pub(crate) fn elements(
        &mut self,
        buffer: &[u8],
        header: usize,
        offset: usize,
        count: usize,
        size: usize,
        align: usize,
    ) -> bool {
        if count == 0 {
            return true; // the offset has no meaning
        }
        let Some(bytes) = count.checked_mul(size) else {
            return false;
        };
        let valid = offset >= header
            && offset <= buffer.len()
            && bytes <= buffer.len() - offset
            && bytes <= self.budget
            && (buffer.as_ptr() as usize + offset) % align == 0;
        if valid {
            self.budget -= bytes;
        }
        valid
    }
}
