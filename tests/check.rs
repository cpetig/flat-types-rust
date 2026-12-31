//! Validation of untrusted data, with all kinds of types
use flat::schema::Schema;
use flat::{Assign, Checker, Creator, Error, Fill, Flat, Scalar, Tuple3, View};
use std::mem::offset_of;

type Text = flat::String<u32>;
type List<T> = flat::Vec<T, u32>;
type Root = List<Tuple3<Item, char, flat::Option<List<Shape>>>>;

#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(u8)]
enum Color {
    Red,
    Green,
}

impl Scalar for Color {
    type Raw = u8;
    fn from_raw(raw: u32) -> Option<Self> {
        [Color::Red, Color::Green].get(raw as usize).copied()
    }
    fn into_raw(self) -> u32 {
        self as u32
    }
    const SCHEMA: &'static [u8] = &[0x6d, 2];
}

#[derive(Clone, Copy)]
#[repr(C)]
#[allow(dead_code)]
union Payload {
    number: u64,
    text: Text,
}

#[derive(Clone, Copy)]
#[repr(C)]
#[allow(dead_code)]
struct Shape {
    discriminant: u8,
    payload: Payload,
}

impl Flat for Shape {
    fn check(view: View<'_, Self>, checker: &mut Checker) -> bool {
        match view.discriminant::<u8>() {
            0 => checker.nested(view.field::<u64>(offset_of!(Shape, payload))),
            1 => checker.nested(view.field::<Text>(offset_of!(Shape, payload))),
            2 => true,
            _ => false,
        }
    }
    fn schema(out: &mut Vec<u8>) {
        out.extend([0x71, 3, 1, 0x77, 1, 0x73, 0]);
    }
}

#[derive(Clone, Copy)]
#[repr(C)]
#[allow(dead_code)]
struct Item {
    color: Color,
    valid: bool,
    texts: List<Text>,
    result: flat::Result<(), List<u16>>,
}

impl Flat for Item {
    fn check(view: View<'_, Self>, checker: &mut Checker) -> bool {
        checker.nested(view.field::<Color>(offset_of!(Item, color)))
            && checker.nested(view.field::<bool>(offset_of!(Item, valid)))
            && checker.nested(view.field::<List<Text>>(offset_of!(Item, texts)))
            && checker.nested(view.field::<flat::Result<(), List<u16>>>(offset_of!(Item, result)))
    }
    fn schema(out: &mut Vec<u8>) {
        out.extend([0x72, 4]);
        Color::schema(out);
        bool::schema(out);
        List::<Text>::schema(out);
        flat::Result::<(), List<u16>>::schema(out);
    }
}

fn fill(buffer: &mut [u8]) -> Result<View<'_, Root>, Error> {
    let mut root = Creator::<Root>::new(buffer);
    root.allocate(2)?;
    for i in 0..2 {
        root.push(|mut w| {
            w.set_0(|mut w| {
                w.field(0, offset_of!(Item, color), |w| w.set(Color::Green))?;
                w.field(1, offset_of!(Item, valid), |w| w.set(true))?;
                w.field(
                    2,
                    offset_of!(Item, texts),
                    |mut w: Creator<'_, List<Text>>| {
                        w.allocate(3)?;
                        for text in ["Grüße", "", "€𝄞"] {
                            w.push(|w| w.set(text))?;
                        }
                        w.finish()
                    },
                )?;
                type R = flat::Result<(), List<u16>>;
                w.field(3, offset_of!(Item, result), |w: Creator<'_, R>| match i {
                    0 => w.ok(|w| w.unit()),
                    _ => w.err(|w| w.copy_from_slice(&[1, 2, 3])),
                })?;
                w.finish_fields(4)
            })?;
            w.set_1(|w| w.set('€'))?;
            w.set_2(|w| {
                w.some(|mut w| {
                    let payload = offset_of!(Shape, payload);
                    w.allocate(3)?;
                    w.push(|w| w.case::<u8, u64>(0, payload, |w| w.set(5)))?;
                    w.push(|w| w.case::<u8, Text>(1, payload, |w| w.set("text")))?;
                    w.push(|w| w.case::<u8, ()>(2, payload, |w| w.unit()))?;
                    w.finish()
                })
            })?;
            w.finish()
        })?;
    }
    root.finish()
}

/// Access everything, the result just prevents that this gets optimized away
fn visit(root: View<'_, Root>) -> u64 {
    let mut sum = 0;
    for element in root.iter() {
        let (item, letter, shapes) = element.get();
        sum += letter.get() as u64;
        sum += item.field::<Color>(offset_of!(Item, color)).get() as u64;
        let texts = item.field::<List<Text>>(offset_of!(Item, texts));
        sum += texts.iter().map(|t| t.as_str().len() as u64).sum::<u64>();
        type R = flat::Result<(), List<u16>>;
        if let Err(list) = item.field::<R>(offset_of!(Item, result)).get() {
            let numbers = list.as_slice().expect("aligned");
            sum += numbers.iter().map(|n| *n as u64).sum::<u64>();
        }
        for shape in shapes.get().iter().flat_map(|list| list.iter()) {
            let payload = offset_of!(Shape, payload);
            sum = sum.wrapping_add(match shape.discriminant::<u8>() {
                0 => shape.field::<u64>(payload).get(),
                1 => shape.field::<Text>(payload).as_str().len() as u64,
                _ => 1,
            });
        }
    }
    sum
}

#[repr(align(8))]
struct Aligned([u8; 1024]);

fn schema_of<T: Flat>() -> Schema {
    let mut bytes = Vec::new();
    T::schema(&mut bytes);
    Schema::parse(&bytes).unwrap()
}

/// Whatever gets accepted has to be readable without a panic
#[test]
fn damaged() {
    let mut buffer = Aligned([0; 1024]);
    let size = fill(&mut buffer.0).unwrap().len();
    let valid = Checker::check::<Root>(&buffer.0[..size]).unwrap();
    assert_eq!(valid.count(), 2);
    let (item, letter, shapes) = valid.get(1).unwrap().get();
    let color = item.field::<Color>(offset_of!(Item, color));
    assert_eq!((color.get(), letter.get()), (Color::Green, '€'));
    assert_eq!(shapes.get().unwrap().count(), 3);

    // xorshift, to avoid a dependency
    let mut state = 0x2545_f491_4f6c_dd1d_u64;
    let mut random = move |limit: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state >> 32) as usize % limit
    };
    // a host has to come to the same result
    let schema = schema_of::<Root>();
    let (mut accepted, mut rejected) = (0, 0);
    for _ in 0..200_000 {
        let mut copy = Aligned(buffer.0);
        let len = if random(8) == 0 {
            random(size + 1)
        } else {
            size
        };
        for _ in 0..1 + random(3) {
            let at = random(size);
            match random(3) {
                0 => copy.0[at] = random(256) as u8,
                1 => copy.0[at] ^= 1 << random(8),
                _ => copy.0[at] = copy.0[at].wrapping_add(random(65) as u8).wrapping_sub(32),
            }
        }
        let result = Checker::check::<Root>(&copy.0[..len]);
        assert_eq!(schema.check(&copy.0[..len]), result.is_ok());
        if accepted < 20_000 {
            // whatever is left doesn't change the value
            let before = result.as_ref().ok().map(|view| visit(*view));
            let mut cleared = Aligned(copy.0);
            assert_eq!(
                schema.check_and_clear(&mut cleared.0[..len]),
                before.is_some()
            );
            match before {
                Some(before) => {
                    let after = Checker::check::<Root>(&cleared.0[..len]).unwrap();
                    assert_eq!(visit(after), before);
                }
                None => assert_eq!(cleared.0, copy.0),
            }
        }
        match result {
            Ok(view) => {
                std::hint::black_box(visit(view));
                accepted += 1;
            }
            Err(_) => rejected += 1,
        }
    }
    // both have to occur, otherwise this doesn't test anything
    assert!(
        accepted > 10_000 && rejected > 10_000,
        "{accepted} {rejected}"
    );
}

/// The bytes only depend on the value, not on the previous contents
#[test]
fn clear_unused() {
    let schema = schema_of::<Root>();
    let write = |old: u8| {
        let mut buffer = Aligned([old; 1024]);
        let size = fill(&mut buffer.0).unwrap().len();
        // larger than the value, with something behind it
        assert!(schema.check_and_clear(&mut buffer.0[..size + 100]));
        assert!(buffer.0[size..size + 100].iter().all(|b| *b == 0));
        assert!(buffer.0[size + 100..].iter().all(|b| *b == old));
        (buffer, size)
    };
    let ((a, size), (b, _)) = (write(0), write(0xa5));
    assert_eq!(a.0[..size], b.0[..size]);
    let view = Checker::check::<Root>(&b.0[..size]).unwrap();
    let mut original = Aligned([0; 1024]);
    let expected = visit(fill(&mut original.0).unwrap());
    assert_eq!(visit(view), expected);

    // record { u8, u32 }: only numbers, but there is padding
    let padded = Schema::parse(&[0x70, 0x72, 2, 0x7d, 0x79]).unwrap();
    let mut data = Aligned([0xff; 1024]);
    data.0[..8].copy_from_slice(&[12, 0, 0, 0, 1, 0, 0, 0]);
    assert!(padded.check_and_clear(&mut data.0[..24]));
    let expected = [
        [12, 0, 0, 0, 1, 0, 0, 0],
        [0, 0, 0, 0, 0xff, 0, 0, 0],
        [0xff; 8],
    ];
    assert_eq!(data.0[..20], expected.concat()[..20]);
    assert_eq!(data.0[20..24], [0; 4]);
}

/// Many lists sharing the same elements would take a time of n^2 to visit
#[test]
fn overlap() {
    const LISTS: usize = 20_000;
    let mut words = vec![8u32, LISTS as u32];
    for i in 0..LISTS {
        words.extend([8 * (LISTS - i) as u32, 8 * LISTS as u32]);
    }
    words.resize(words.len() + 2 * LISTS, 0);
    let bytes: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
    // `Vec<u8>` isn't aligned in general
    let mut aligned = vec![0u64; bytes.len().div_ceil(8)];
    for (word, bytes) in aligned.iter_mut().zip(bytes.chunks(8)) {
        *word = u64::from_ne_bytes(bytes.try_into().unwrap());
    }
    let bytes = unsafe { std::slice::from_raw_parts(aligned.as_ptr().cast::<u8>(), bytes.len()) };
    assert!(Checker::check::<List<List<bool>>>(bytes).is_err());
    assert!(Checker::check::<List<Text>>(bytes).is_err());
    assert!(!schema_of::<List<List<bool>>>().check(bytes));
    assert!(!schema_of::<List<Text>>().check(bytes));
}

#[test]
fn empty_lists_ignore_the_offset() {
    let mut buffer = Aligned([0xff; 1024]);
    buffer.0[4..8].fill(0);
    let view = Checker::check::<List<u64>>(&buffer.0[..8]).unwrap();
    assert_eq!((view.iter().count(), view.as_slice()), (0, Some(&[][..])));
    let view = Checker::check::<Text>(&buffer.0[..8]).unwrap();
    assert_eq!(view.as_str(), "");
}

/// `list<T, N>` is stored in place
#[test]
fn fixed_length() {
    type Rows = [flat::Tuple2<[Text; 2], [u16; 3]>; 2];
    let write = |old: u8, count: usize| {
        let mut buffer = Aligned([old; 1024]);
        let mut rows = Creator::<Rows>::new(&mut buffer.0);
        for i in 0..count {
            rows.push(|mut w| {
                w.set_0(|mut w| {
                    w.push(|w| w.set("first"))?;
                    w.push(|w| w.set(["y", "x"][i]))?;
                    w.finish()
                })?;
                w.set_1(|w| w.set([1, 2, i as u16]))?;
                w.finish()
            })
            .unwrap();
        }
        (rows.finish().map(|view| view.len()), buffer)
    };
    assert!(write(0, 1).0.is_err()); // incomplete
    let (size, mut buffer) = write(0xa5, 2);
    let size = size.unwrap();
    let mut third = Creator::<[u8; 2]>::new(&mut [0; 2]).push(|w| w.set(1));
    assert!(third.is_ok());
    third = Creator::<[u8; 0]>::new(&mut []).push(|w| w.set(1));
    assert!(third.is_err());

    let schema = schema_of::<Rows>();
    assert!(schema.check_and_clear(&mut buffer.0));
    assert_eq!(buffer.0[..size], write(0, 2).1 .0[..size]);
    let view = Checker::check::<Rows>(&buffer.0[..size]).unwrap();
    let (texts, numbers) = view.get(1).unwrap().get();
    assert_eq!(format!("{texts:?} {numbers:?}"), "[first, x] [1, 2, 1]");
    assert_eq!(numbers.as_array(), Some(&[1, 2, 1]));
    assert!(view.get(2).is_none() && numbers.iter().len() == 3);

    // a damaged string in the last element, and a buffer which is too short for all elements
    let last = size_of::<Rows>() / 2 + 12;
    buffer.0[last..last + 4].copy_from_slice(&2000u32.to_le_bytes());
    for len in [size, size_of::<Rows>() - 1] {
        assert!(Checker::check::<Rows>(&buffer.0[..len]).is_err());
        assert!(!schema.check(&buffer.0[..len]));
    }
    let mut bytes = Vec::new();
    <[u8; 300]>::schema(&mut bytes);
    assert_eq!(bytes, [0x67, 0x7d, 0xac, 0x02]);
}

/// Descriptions come from guests as well
#[test]
fn invalid_schemas() {
    let nested = |depth: usize| [vec![0x70; depth], vec![0x7d]].concat();
    assert!(Schema::parse(&nested(63)).is_some());
    let invalid: &[&[u8]] = &[
        &[],
        &[0x70],                               // missing element
        &[0x7d, 0x7d],                         // more than one type
        &[0x72, 0],                            // no fields
        &[0x72, 2, 0x7d],                      // missing field
        &[0x6e, 33],                           // too many flags
        &[0x6d, 0x81, 0],                      // longer than necessary
        &[0x6d, 0xff, 0xff, 0xff, 0xff, 0x7f], // too large
        &[0x6b, 1, 0x7d],                      // option doesn't have a flag
        &[0x6a, 2, 0],                         // unknown flag
        &[0x68, 0],                            // handle
        &[0x67, 0x7d],                         // missing length
        &[0x67, 0x7d, 0],                      // no elements
        // larger than any block, also if the size overflows
        &[0x67, 0x77, 0xff, 0xff, 0xff, 0xff, 0x0f],
        &[
            &[0x67; 9][..],
            &[0x7d],
            &[0xff, 0xff, 0xff, 0xff, 0x0f].repeat(9),
        ]
        .concat(),
        &nested(64),
        &nested(100_000),
        &[vec![0x72, 0xff, 0xff, 0x03], vec![0x7d; 0xffff]].concat(),
    ];
    for bytes in invalid {
        let start = &bytes[..bytes.len().min(8)];
        assert!(Schema::parse(bytes).is_none(), "{start:x?}");
    }
    let many = Schema::parse(&[0x6d, 0x81, 0x02]).unwrap(); // 257 cases need two bytes
    let data = Aligned([1; 1024]);
    assert!(!many.check(&data.0[..1]));
    assert!(!many.check(&data.0[..2])); // 257 is the first invalid one
    assert!(Schema::parse(&[0x6d, 0x82, 0x02])
        .unwrap()
        .check(&data.0[..2]));
}
