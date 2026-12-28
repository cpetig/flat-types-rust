//! `option` and `result`: a discriminant byte followed by the (aligned) payload
use crate::{Creator, Error, View};
use std::fmt::Debug;
use std::mem::offset_of;

#[derive(Copy, Clone)]
#[repr(C)]
#[allow(dead_code)]
pub struct Option<T: Copy> {
    discriminant: u8,
    payload: T,
}

#[derive(Copy, Clone)]
#[repr(C)]
#[allow(dead_code)]
union Either<T: Copy, E: Copy> {
    ok: T,
    err: E,
}

/// Use `()` for a missing payload
#[derive(Copy, Clone)]
#[repr(C)]
#[allow(dead_code)]
pub struct Result<T: Copy, E: Copy> {
    discriminant: u8,
    payload: Either<T, E>,
}

impl<'a, T: Copy> Creator<'a, T> {
    fn discriminant(&mut self, value: u8) -> std::result::Result<(), Error> {
        if self.current_end > self.buffer.len() {
            return Err(Error::BufferTooSmall);
        }
        self.buffer[0] = value;
        Ok(())
    }

    fn with_payload<U: Copy>(
        mut self,
        discriminant: u8,
        offset: usize,
        f: impl for<'s> FnOnce(Creator<'s, U>) -> std::result::Result<View<'s, U>, Error>,
    ) -> std::result::Result<View<'a, T>, Error> {
        self.discriminant(discriminant)?;
        self.nested(offset, f)?;
        Ok(View::new(&self.buffer[..self.current_end]))
    }
}

impl<'a> Creator<'a, ()> {
    /// the only value of the unit type
    pub fn unit(self) -> std::result::Result<View<'a, ()>, Error> {
        Ok(View::new(&self.buffer[..self.current_end]))
    }
}

impl<'a> Debug for View<'a, ()> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("()")
    }
}

impl<'a, T: Copy> Creator<'a, Option<T>> {
    pub fn none(mut self) -> std::result::Result<View<'a, Option<T>>, Error> {
        self.discriminant(0)?;
        Ok(View::new(&self.buffer[..self.current_end]))
    }
    pub fn some(
        self,
        f: impl for<'s> FnOnce(Creator<'s, T>) -> std::result::Result<View<'s, T>, Error>,
    ) -> std::result::Result<View<'a, Option<T>>, Error> {
        self.with_payload(1, offset_of!(Option<T>, payload), f)
    }
}

impl<'a, T: Copy> View<'a, Option<T>> {
    pub fn get(&self) -> std::option::Option<View<'a, T>> {
        match self.buffer[0] {
            0 => None,
            1 => Some(self.field(offset_of!(Option<T>, payload))),
            _ => panic!("invalid discriminant"),
        }
    }
}

impl<'a, T: Copy> Debug for View<'a, Option<T>>
where
    View<'a, T>: Debug,
{
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.get().fmt(f)
    }
}

impl<'a, T: Copy, E: Copy> Creator<'a, Result<T, E>> {
    pub fn ok(
        self,
        f: impl for<'s> FnOnce(Creator<'s, T>) -> std::result::Result<View<'s, T>, Error>,
    ) -> std::result::Result<View<'a, Result<T, E>>, Error> {
        self.with_payload(0, offset_of!(Result<T, E>, payload), f)
    }
    pub fn err(
        self,
        f: impl for<'s> FnOnce(Creator<'s, E>) -> std::result::Result<View<'s, E>, Error>,
    ) -> std::result::Result<View<'a, Result<T, E>>, Error> {
        self.with_payload(1, offset_of!(Result<T, E>, payload), f)
    }
}

impl<'a, T: Copy, E: Copy> View<'a, Result<T, E>> {
    pub fn get(&self) -> std::result::Result<View<'a, T>, View<'a, E>> {
        let offset = offset_of!(Result<T, E>, payload);
        match self.buffer[0] {
            0 => Ok(self.field(offset)),
            1 => Err(self.field(offset)),
            _ => panic!("invalid discriminant"),
        }
    }
}

impl<'a, T: Copy, E: Copy> Debug for View<'a, Result<T, E>>
where
    View<'a, T>: Debug,
    View<'a, E>: Debug,
{
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.get().fmt(f)
    }
}
