//! Validation without knowing the type at compile time, for a host.
//!
//! A type is described by bytes, which are the same for all languages. They follow the binary
//! format of component model types, but nested types are included in place, and there are no
//! names: only what matters for the layout. Numbers are LEB128 encoded.
//!
//! | type | bytes |
//! | - | - |
//! | `bool`, `s8`, `u8`, .. `f64`, `char`, `string` | `0x7f`, `0x7e`, `0x7d`, .. `0x75`, `0x74`, `0x73` |
//! | `record`, `tuple` | `0x72` number of fields, their types |
//! | `variant` | `0x71` number of cases, for each `0x00` or `0x01` type |
//! | `list` | `0x70` type |
//! | `flags`, `enum` | `0x6e`, `0x6d` number of flags or cases |
//! | `option` | `0x6b` type |
//! | `result` | `0x6a`, for both cases `0x00` or `0x01` type |
use crate::Checker;

pub(crate) const BOOL: u8 = 0x7f;
pub(crate) const CHAR: u8 = 0x74;
pub(crate) const STRING: u8 = 0x73;
pub(crate) const RECORD: u8 = 0x72;
const VARIANT: u8 = 0x71;
pub(crate) const LIST: u8 = 0x70;
const FLAGS: u8 = 0x6e;
const ENUM: u8 = 0x6d;
pub(crate) const OPTION: u8 = 0x6b;
pub(crate) const RESULT: u8 = 0x6a;

/// A description, see [`Flat::schema`](crate::Flat::schema)
pub type Bytes = Vec<u8>;

/// Descriptions come from guests: this limits the recursion
const MAX_DEPTH: u32 = 64;
const MAX_LENGTH: usize = 65536;

/// A parsed description
#[derive(Debug)]
pub struct Schema(Node);

#[derive(Debug)]
struct Node {
    size: usize,
    align: usize,
    kind: Kind,
}

#[derive(Debug)]
enum Kind {
    /// every bit pattern is valid
    Any,
    Bool,
    Char,
    String,
    List(Box<Node>),
    /// position and type, without the ones which are always valid
    Record(Vec<(usize, Node)>),
    /// position of the payload
    Variant(usize, Vec<Option<Node>>),
    /// number of cases
    Enum(u32),
    /// all known flags
    Flags(u32),
}

struct Parser<'a>(&'a [u8]);

impl Parser<'_> {
    fn byte(&mut self) -> Option<u8> {
        let (first, rest) = self.0.split_first()?;
        self.0 = rest;
        Some(*first)
    }

    /// not zero: types without a value don't exist
    fn number(&mut self) -> Option<u32> {
        let mut result = 0u32;
        for shift in (0..32).step_by(7) {
            let byte = self.byte()?;
            let bits = (byte & 0x7f) as u32;
            if bits << shift >> shift != bits {
                return None;
            }
            result |= bits << shift;
            if byte & 0x80 == 0 {
                // only the shortest encoding, so that equal types have equal bytes
                return (result != 0 && (byte != 0 || shift == 0)).then_some(result);
            }
        }
        None
    }

    fn optional(&mut self, depth: u32) -> Option<Option<Node>> {
        match self.byte()? {
            0 => Some(None),
            1 => Some(Some(self.node(depth)?)),
            _ => None,
        }
    }

    fn node(&mut self, depth: u32) -> Option<Node> {
        let depth = depth.checked_sub(1)?;
        let plain = |size, kind| Node {
            size,
            align: size,
            kind,
        };
        Some(match self.byte()? {
            BOOL => plain(1, Kind::Bool),
            0x7d | 0x7e => plain(1, Kind::Any),
            0x7b | 0x7c => plain(2, Kind::Any),
            0x79 | 0x7a | 0x76 => plain(4, Kind::Any),
            0x77 | 0x78 | 0x75 => plain(8, Kind::Any),
            CHAR => plain(4, Kind::Char),
            STRING => Node {
                size: 8,
                align: 4,
                kind: Kind::String,
            },
            LIST => Node {
                size: 8,
                align: 4,
                kind: Kind::List(Box::new(self.node(depth)?)),
            },
            RECORD => {
                let (mut end, mut align, mut fields) = (0usize, 1, Vec::new());
                for _ in 0..self.number()? {
                    let field = self.node(depth)?;
                    let position = end.next_multiple_of(field.align);
                    end = position + field.size;
                    align = align.max(field.align);
                    if !field.always_valid() {
                        fields.push((position, field));
                    }
                }
                Node {
                    size: end.next_multiple_of(align),
                    align,
                    kind: match fields.is_empty() {
                        true => Kind::Any,
                        false => Kind::Record(fields),
                    },
                }
            }
            VARIANT => {
                let count = self.number()?;
                let mut cases = Vec::new();
                for _ in 0..count {
                    cases.push(self.optional(depth)?);
                }
                variant(cases)
            }
            OPTION => variant(vec![None, Some(self.node(depth)?)]),
            RESULT => variant(vec![self.optional(depth)?, self.optional(depth)?]),
            ENUM => {
                let count = self.number()?;
                plain(tag_size(count as usize), Kind::Enum(count))
            }
            FLAGS => {
                let count = self.number()?;
                let size = match count {
                    1..=8 => 1,
                    9..=16 => 2,
                    17..=32 => 4,
                    _ => return None,
                };
                plain(size, Kind::Flags(u32::MAX >> (32 - count)))
            }
            _ => return None,
        })
    }
}

fn tag_size(count: usize) -> usize {
    match count {
        0..=0x100 => 1,
        0x101..=0x1_0000 => 2,
        _ => 4,
    }
}

fn variant(cases: Vec<Option<Node>>) -> Node {
    let tag = tag_size(cases.len());
    let payloads = || cases.iter().flatten();
    let payload_align = payloads().map(|n| n.align).max().unwrap_or(1);
    let size = payloads().map(|n| n.size).max().unwrap_or(0);
    let position = tag.next_multiple_of(payload_align);
    let align = tag.max(payload_align);
    Node {
        size: (position + size).next_multiple_of(align),
        align,
        kind: Kind::Variant(position, cases),
    }
}

impl Node {
    fn always_valid(&self) -> bool {
        matches!(self.kind, Kind::Any)
    }

    /// `data` starts with this value and continues up to the end of the block
    fn check(&self, data: &[u8], checker: &mut Checker) -> bool {
        match &self.kind {
            Kind::Any => true,
            Kind::Bool => data[0] <= 1,
            Kind::Char => char::from_u32(raw(data, 4)).is_some(),
            Kind::Enum(count) => raw(data, self.size) < *count,
            Kind::Flags(all) => raw(data, self.size) & !all == 0,
            Kind::String => {
                let (offset, len) = list(data);
                checker.elements(data, 8, offset, len, 1, 1)
                    && (len == 0 || std::str::from_utf8(&data[offset..offset + len]).is_ok())
            }
            Kind::List(element) => {
                let (offset, len) = list(data);
                checker.elements(data, 8, offset, len, element.size, element.align)
                    && (element.always_valid()
                        || (0..len)
                            .all(|i| element.check(&data[offset + i * element.size..], checker)))
            }
            Kind::Record(fields) => {
                (fields.iter()).all(|(position, field)| field.check(&data[*position..], checker))
            }
            Kind::Variant(position, cases) => {
                match cases.get(raw(data, tag_size(cases.len())) as usize) {
                    Some(Some(payload)) => payload.check(&data[*position..], checker),
                    Some(None) => true,
                    None => false,
                }
            }
        }
    }
}

/// little endian, as in wasm
fn raw(data: &[u8], size: usize) -> u32 {
    let mut bytes = [0; 4];
    bytes[..size].copy_from_slice(&data[..size]);
    u32::from_le_bytes(bytes)
}

/// offset and number of elements
fn list(data: &[u8]) -> (usize, usize) {
    (raw(data, 4) as usize, raw(&data[4..], 4) as usize)
}

impl Schema {
    /// `None` if this isn't a valid description
    pub fn parse(bytes: &[u8]) -> Option<Self> {
        if bytes.len() > MAX_LENGTH {
            return None;
        }
        let mut parser = Parser(bytes);
        let node = parser.node(MAX_DEPTH)?;
        parser.0.is_empty().then_some(Schema(node))
    }

    /// Does the buffer start with a valid value? The same as [`Checker::check`], for a type which
    /// is only known at run time.
    pub fn check(&self, buffer: &[u8]) -> bool {
        let Some(budget) = buffer.len().checked_sub(self.0.size) else {
            return false;
        };
        buffer.as_ptr() as usize % self.0.align == 0
            && self.0.check(buffer, &mut Checker::with_budget(budget))
    }
}
