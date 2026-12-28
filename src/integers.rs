//! Primitive types: integers, floats, bool and char, always little endian
use crate::{Assign, Creator, Error, View};
use std::fmt::Debug;

/// Primitive types where every bit pattern is valid, so that lists of them can be accessed
/// as slices.
///
/// # Safety
/// Only for types without padding and without invalid bit patterns.
pub unsafe trait Plain: Copy {}

macro_rules! primitive {
    ($($t:ty, $repr:ty, |$raw:ident| $decode:expr, |$val:ident| $encode:expr;)*) => {$(
        impl<'a> View<'a, $t> {
            /// read the value, panics if the buffer is too short or the value is invalid
            pub fn get(&self) -> $t {
                const N: usize = std::mem::size_of::<$repr>();
                let $raw = <$repr>::from_le_bytes(self.buffer[..N].try_into().unwrap());
                $decode
            }
        }

        impl<'a> Debug for View<'a, $t> {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                Debug::fmt(&self.get(), f)
            }
        }

        impl<'a> super::view::Visit<$t> for View<'a, $t> {
            fn visit<F: FnMut($t)>(&self, mut f: F) {
                f(self.get())
            }
        }

        impl<'a> Assign<'a, $t, $t> for Creator<'a, $t> {
            fn set(self, $val: $t) -> Result<View<'a, $t>, Error> {
                const N: usize = std::mem::size_of::<$repr>();
                let bytes = <$repr>::to_le_bytes($encode);
                self.buffer
                    .get_mut(..N)
                    .ok_or(Error::BufferTooSmall)?
                    .copy_from_slice(&bytes);
                Ok(View::new(&self.buffer[0..self.current_end]))
            }
        }
    )*};
}

macro_rules! plain {
    ($($t:ty)*) => {$(
        primitive!($t, $t, |raw| raw, |value| value;);
        // Safety: integers and floats have neither padding nor invalid values
        unsafe impl Plain for $t {}
    )*};
}

plain!(u8 i8 u16 i16 u32 i32 u64 i64 f32 f64);
primitive! {
    bool, u8, |raw| raw != 0, |value| value as u8;
    char, u32, |raw| char::from_u32(raw).expect("valid char"), |value| value as u32;
}
