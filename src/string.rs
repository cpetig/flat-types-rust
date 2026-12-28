use super::{Assign, Creator, Error, IndexType, View};
use std::fmt::Debug;

/// String inside a flat buffer
#[derive(Copy, Clone)]
#[repr(C)]
#[allow(dead_code)]
pub struct String<IDX> {
    delta: IDX,
    length: IDX,
}

impl<'a, IDX: IndexType + Copy> View<'a, String<IDX>> {
    /// the contents, cut off at the first invalid UTF-8 sequence
    pub fn as_str(&self) -> &'a str {
        let start = IDX::read(self.buffer);
        let len = IDX::read(&self.buffer[std::mem::size_of::<IDX>()..]);
        let view = &self.buffer[start..][..len];
        std::str::from_utf8(view)
            .or_else(|e| std::str::from_utf8(&view[..e.valid_up_to()]))
            .unwrap()
    }
}

impl<'a, IDX: IndexType + Copy> Debug for View<'a, String<IDX>> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

impl<'a, IDX: IndexType + Copy> Assign<'a, &str, String<IDX>> for Creator<'a, String<IDX>> {
    fn set(mut self, value: &str) -> Result<View<'a, String<IDX>>, Error> {
        let len = value.len();
        let data_pos = self.reserve::<u8>(len)?;
        IDX::write(self.buffer, data_pos)?;
        IDX::write(&mut self.buffer[core::mem::size_of::<IDX>()..], len)?;
        self.buffer[data_pos..data_pos + len].copy_from_slice(value.as_bytes());
        Ok(View::new(&self.buffer[0..self.current_end]))
    }
}

impl<'a, IDX: IndexType + Copy> super::view::Visit<&'a str> for View<'a, String<IDX>> {
    fn visit<F: FnMut(&'a str)>(&self, mut f: F) {
        f(self.as_str());
    }
}
