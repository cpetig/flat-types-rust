use super::{Assign, Checker, Creator, Error, Flat, IndexType, View};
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
    fn bytes(&self) -> &'a [u8] {
        let start = IDX::read(self.buffer);
        match IDX::read(&self.buffer[size_of::<IDX>()..]) {
            // the offset has no meaning
            0 => &[],
            len => &self.buffer[start..][..len],
        }
    }

    /// the contents, cut off at the first invalid UTF-8 sequence
    pub fn as_str(&self) -> &'a str {
        let view = self.bytes();
        std::str::from_utf8(view)
            .or_else(|e| std::str::from_utf8(&view[..e.valid_up_to()]))
            .unwrap()
    }
}

impl Flat for String<u32> {
    fn check(view: View<'_, Self>, checker: &mut Checker) -> bool {
        let offset = u32::read(view.buffer);
        let len = u32::read(&view.buffer[4..]);
        checker.elements(view.buffer, 8, offset, len, 1, 1)
            && std::str::from_utf8(view.bytes()).is_ok()
    }
    fn schema(out: &mut Vec<u8>) {
        out.push(crate::schema::STRING);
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
