mod array;
mod check;
mod error;
mod index_type;
mod integers;
mod option;
mod scalar;
pub mod schema;
mod string;
mod tuple;
mod vec;
mod view;
mod writer;

pub use check::{Checker, Flat};
pub use error::Error;
pub use index_type::IndexType;
pub use integers::Plain;
pub use option::{Option, Result};
pub use scalar::Scalar;
pub use string::String;
pub use tuple::*;
pub use vec::Vec;
pub use view::{View, Visit};
pub use writer::{Assign, Creator, Fill};

#[cfg(test)]
mod tests {
    mod mystruct;

    // explicit, because `*` would shadow Option and Result
    use super::{Assign, Creator, Error, Fill, String, Vec, View, Visit};
    use mystruct::{MyStruct, SmallIndex};

    #[test]
    fn reading() {
        let buffer: [u8; 22] = [
            /* toplevel vec */ 2, 2, /* 1st level entries(2 vecs) */ 4, 3, 12, 1,
            /* 2nd level entries (3 strings) */ 6, 1, 5, 1, 4, 2, /* String */ b'A',
            /* String */ b'B', /* String */ b'C', b'C',
            /* 2nd level entries (1 string) */ 2, 4, /* String */ b't', b'e', b's', b't',
        ];
        let str = View::<String<SmallIndex>>::new(&buffer[16..]);
        assert_eq!(format!("{str:?}"), "test");
        let str = View::<String<SmallIndex>>::new(&buffer[6..]);
        assert_eq!(format!("{str:?}"), "A");
        let str = View::<String<SmallIndex>>::new(&buffer[10..]);
        assert_eq!(format!("{str:?}"), "CC");
        let vec = View::<Vec<String<SmallIndex>, SmallIndex>>::new(&buffer[2..]);
        assert_eq!(format!("{vec:?}"), "[A, B, CC]");
        let vec = View::<Vec<Vec<String<SmallIndex>, SmallIndex>, SmallIndex>>::new(&buffer);
        assert_eq!(format!("{vec:?}"), "[[A, B, CC], [test]]");
    }

    #[test]
    fn writing() {
        let mut writebuffer = [0u8; 256];
        let writer = Creator::<String<SmallIndex>>::new(&mut writebuffer);
        let view = writer.set("test").expect("write ok");
        assert_eq!(format!("{view:?}"), "test");
        view.visit(|v| assert_eq!(v, "test"));

        let mut writer = Creator::<Vec<String<SmallIndex>, SmallIndex>>::new(&mut writebuffer);
        writer.allocate(2).expect("root alloc");
        writer.push(|w| w.set("hello")).expect("element created");
        writer.push(|w| w.set("world")).expect("element created");
        let view = writer.finish().expect("ready");
        assert_eq!(format!("{view:?}"), "[hello, world]");
        view.visit(|e| e.visit(|s| assert!(s == "hello" || s == "world")));

        let mut writer =
            Creator::<Vec<Vec<String<SmallIndex>, SmallIndex>, SmallIndex>>::new(&mut writebuffer);
        writer.allocate(2).expect("root alloc");
        writer
            .push(|mut w| {
                w.allocate(3)?;
                w.push(|s| s.set("A"))?;
                w.push(|s| s.set("B"))?;
                w.push(|s| s.set("C"))?;
                w.finish()
            })
            .expect("subvec1 created");
        writer
            .push(|mut w| {
                w.allocate(1)?;
                w.push(|s| s.set("test"))?;
                w.finish()
            })
            .expect("subvec2 created");
        let view = writer.finish().expect("ready");
        dbg!(&view.buffer);
        assert_eq!(format!("{view:?}"), "[[A, B, C], [test]]");
    }

    #[test]
    fn example_struct() {
        #[repr(align(4))]
        struct AlignedArray<const N: usize>([u8; N]);
        let buffer = AlignedArray::<16>([
            4, 2, 10, 4, // Vec<u32>
            42, 0, 0, 0, 21, 205, 91, 7, // String "yolo"
            121, 111, 108, 111,
        ]);

        let str = View::<MyStruct>::new(&buffer.0);
        assert_eq!(
            format!("{str:?}"),
            "MyStruct { a: [42, 123456789], b: yolo }"
        );

        use mystruct::FillMyStruct;
        let mut writebuffer = [0u8; 256];
        let mut writer = Creator::<MyStruct>::new(&mut writebuffer);
        writer
            .set_a(|mut w| {
                w.allocate(3)?;
                w.push(|s| s.set(1))?;
                w.push(|s| s.set(2))?;
                w.push(|s| s.set(3))?;
                w.finish()
            })
            .unwrap();
        writer.set_b(|w| w.set("hello")).unwrap();
        let view = writer.finish().expect("ready");
        dbg!(&view.buffer);
        assert_eq!(format!("{view:?}"), "MyStruct { a: [1, 2, 3], b: hello }");
    }

    #[repr(align(8))]
    struct Aligned<const N: usize>([u8; N]);

    /// u32 indices: the canonical ABI layout with self-relative pointers
    #[test]
    fn canonical_layout() {
        let mut buffer = Aligned([0u8; 64]);
        let mut writer = Creator::<Vec<String<u32>, u32>>::new(&mut buffer.0);
        writer.allocate(2).unwrap();
        writer.push(|w| w.set("ab")).unwrap();
        writer.push(|w| w.set("c")).unwrap();
        let view = writer.finish().unwrap();
        assert_eq!(view.count(), 2);
        assert_eq!(view.get(1).unwrap().as_str(), "c");
        assert!(view.get(2).is_none());
        #[rustfmt::skip]
        assert_eq!(view.buffer, [
            8, 0, 0, 0, 2, 0, 0, 0, // vec
            16, 0, 0, 0, 2, 0, 0, 0, // first string
            10, 0, 0, 0, 1, 0, 0, 0, // second string
            b'a', b'b', b'c',
        ]);
    }

    #[test]
    fn slices_are_aligned() {
        let mut buffer = Aligned([0xffu8; 64]);
        let mut writer = Creator::<Vec<Vec<f64, u32>, u32>>::new(&mut buffer.0);
        writer.allocate(2).unwrap();
        writer.push(|w| w.copy_from_slice(&[1.5])).unwrap();
        writer.push(|w| w.fill_slice(2, |s| s[1] = 2.5)).unwrap();
        let view = writer.finish().unwrap();
        assert_eq!(view.get(0).unwrap().as_slice(), Some(&[1.5][..]));
        assert_eq!(view.get(1).unwrap().as_slice(), Some(&[0.0, 2.5][..]));
    }

    /// The writers for C and C++ leave empty lists zero initialized
    #[test]
    fn empty_list_without_offset() {
        // the list isn't aligned for its elements
        let buffer = Aligned([0u8; 12]);
        let view = View::<Vec<u64, u32>>::new(&buffer.0[4..]);
        assert_eq!(view.count(), 0);
        assert_eq!(view.iter().count(), 0);
        assert_eq!(view.as_slice(), Some(&[][..]));
    }

    #[test]
    fn overflow_is_an_error() {
        for size in 0..27 {
            let mut buffer = Aligned([0u8; 27]);
            let mut writer = Creator::<Vec<String<u32>, u32>>::new(&mut buffer.0[..size]);
            let result = writer
                .allocate(2)
                .and_then(|()| writer.push(|w| w.set("ab")))
                .and_then(|()| writer.push(|w| w.set("c")));
            assert!(matches!(result, Err(Error::BufferTooSmall)), "{size}");
            let mut buffer = Aligned([0u8; 27]);
            if size < 4 {
                let small = Creator::<u32>::new(&mut buffer.0[..size]).set(1);
                assert!(matches!(small, Err(Error::BufferTooSmall)));
            }
        }
        // a list which was never allocated in a too small buffer
        let writer = Creator::<Vec<u32, u32>>::new(&mut []);
        assert!(matches!(writer.finish(), Err(Error::BufferTooSmall)));
    }

    #[test]
    fn ignored_error_cannot_be_finished() {
        let mut buffer = Aligned([0u8; 20]);
        let mut writer = Creator::<Vec<String<u32>, u32>>::new(&mut buffer.0);
        writer.allocate(1).unwrap();
        assert!(writer.push(|w| w.set("too long")).is_err());
        assert!(writer.finish().is_err());
    }

    #[test]
    fn foreign_view_is_rejected() {
        let mut buffer = Aligned([0u8; 64]);
        let mut writer = Creator::<Vec<u32, u32>>::new(&mut buffer.0);
        writer.allocate(1).unwrap();
        assert!(writer.push(|_| Ok(View::new(&[0; 60]))).is_err());
    }

    #[test]
    fn option_and_result() {
        type Text = String<u32>;
        let mut buffer = Aligned([0u8; 64]);
        let view = Creator::<super::Option<Text>>::new(&mut buffer.0)
            .some(|w| w.set("hi"))
            .unwrap();
        assert_eq!(view.get().unwrap().as_str(), "hi");
        assert_eq!(view.len(), 14);
        let view = Creator::<super::Option<Text>>::new(&mut buffer.0)
            .none()
            .unwrap();
        assert!(view.get().is_none());
        let view = Creator::<super::Result<u64, Text>>::new(&mut buffer.0)
            .err(|w| w.set("oh"))
            .unwrap();
        assert_eq!(format!("{view:?}"), "Err(oh)");
        let view = Creator::<super::Result<(), Text>>::new(&mut buffer.0)
            .ok(|w| w.unit())
            .unwrap();
        assert!(view.get().is_ok());
    }
}
