use super::Error;

pub trait IndexType {
    fn read(buffer: &[u8]) -> usize;
    fn write(buffer: &mut [u8], value: usize) -> Result<usize, Error>;
}

macro_rules! index_type {
    ($($t:ty)*) => {$(
        impl IndexType for $t {
            fn read(buffer: &[u8]) -> usize {
                const N: usize = std::mem::size_of::<$t>();
                <$t>::from_le_bytes(buffer[..N].try_into().unwrap()) as usize
            }

            fn write(buffer: &mut [u8], value: usize) -> Result<usize, Error> {
                const N: usize = std::mem::size_of::<$t>();
                let value = <$t>::try_from(value).map_err(|_| Error::InvalidValue)?;
                buffer
                    .get_mut(..N)
                    .ok_or(Error::BufferTooSmall)?
                    .copy_from_slice(&value.to_le_bytes());
                Ok(N)
            }
        }
    )*};
}

// u32 gives the layout of the canonical ABI for wasm32, just with self-relative pointers
index_type!(u8 u16 u32);
