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
//! | `list`, `map` | `0x70` type, a `map` is a list of tuples (key and value) |
//! | `list` with a fixed length | `0x67` type, number of elements |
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
pub(crate) const ARRAY: u8 = 0x67;

/// A description, see [`Flat::schema`](crate::Flat::schema)
pub type Bytes = Vec<u8>;

/// Descriptions come from guests: this limits the recursion
const MAX_DEPTH: u32 = 64;
const MAX_LENGTH: usize = 65536;
/// A block isn't larger, so there can't be a value of a larger type
const MAX_SIZE: usize = u32::MAX as usize;

/// LEB128
pub(crate) fn write_number(out: &mut Bytes, mut value: usize) {
    while value >= 0x80 {
        out.push(value as u8 | 0x80);
        value >>= 7;
    }
    out.push(value as u8);
}

/// A parsed description
#[derive(Debug)]
pub struct Schema(Node);

#[derive(Debug)]
struct Node {
    size: usize,
    align: usize,
    kind: Kind,
    /// every bit pattern is valid
    always_valid: bool,
    /// the value uses all of its bytes and doesn't refer to others
    dense: bool,
}

#[derive(Debug)]
enum Kind {
    /// a number
    Any,
    Bool,
    Char,
    String,
    List(Box<Node>),
    /// a list with a fixed length, stored in place
    Array(Box<Node>, usize),
    /// position and type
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
            always_valid: matches!(kind, Kind::Any),
            kind,
            dense: true,
        };
        let reference = |kind| Node {
            size: 8,
            align: 4,
            kind,
            always_valid: false,
            dense: false,
        };
        Some(match self.byte()? {
            BOOL => plain(1, Kind::Bool),
            0x7d | 0x7e => plain(1, Kind::Any),
            0x7b | 0x7c => plain(2, Kind::Any),
            0x79 | 0x7a | 0x76 => plain(4, Kind::Any),
            0x77 | 0x78 | 0x75 => plain(8, Kind::Any),
            CHAR => plain(4, Kind::Char),
            STRING => reference(Kind::String),
            LIST => reference(Kind::List(Box::new(self.node(depth)?))),
            ARRAY => {
                let element = self.node(depth)?;
                let count = self.number()? as usize;
                Node {
                    size: element.size.checked_mul(count).filter(|s| *s <= MAX_SIZE)?,
                    align: element.align,
                    always_valid: element.always_valid,
                    dense: element.dense,
                    kind: Kind::Array(Box::new(element), count),
                }
            }
            RECORD => {
                let (mut end, mut align, mut fields) = (0usize, 1, Vec::new());
                for _ in 0..self.number()? {
                    let field = self.node(depth)?;
                    let position = end.next_multiple_of(field.align);
                    end = position + field.size;
                    align = align.max(field.align);
                    if end > MAX_SIZE {
                        return None;
                    }
                    fields.push((position, field));
                }
                let size = end.next_multiple_of(align);
                let used: usize = fields.iter().map(|(_, field)| field.size).sum();
                Node {
                    size,
                    align,
                    always_valid: fields.iter().all(|(_, field)| field.always_valid),
                    dense: used == size && fields.iter().all(|(_, field)| field.dense),
                    kind: Kind::Record(fields),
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
        always_valid: false,
        dense: size == 0,
        kind: Kind::Variant(position, cases),
    }
}

impl Node {
    /// `data` starts with this value and continues up to the end of the block
    fn check(&self, data: &[u8], checker: &mut Checker) -> bool {
        if self.always_valid {
            return true;
        }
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
                    && (element.always_valid
                        || (0..len)
                            .all(|i| element.check(&data[offset + i * element.size..], checker)))
            }
            Kind::Array(element, count) => {
                (0..*count).all(|i| element.check(&data[i * element.size..], checker))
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

/// Which bytes of a block belong to the value.
///
/// Values are usually written from start to end, so there are only a few contiguous runs. The map is
/// just needed if there are more of them.
struct Used {
    runs: [(usize, usize); RUNS],
    count: usize,
    /// one bit for each byte, empty if it isn't needed
    map: Vec<u64>,
    len: usize,
}

const RUNS: usize = 4;

impl Used {
    fn new(len: usize) -> Self {
        Used {
            runs: [(0, 0); RUNS],
            count: 0,
            map: Vec::new(),
            len,
        }
    }

    fn mark(&mut self, start: usize, len: usize) {
        for run in self.runs[..self.count].iter_mut() {
            if run.1 == start {
                run.1 += len;
                return;
            }
        }
        if self.count == RUNS {
            // give up the one which is most likely complete
            let (start, end) = self.runs[0];
            self.mark_map(start, end);
            self.runs.copy_within(1.., 0);
            self.count -= 1;
        }
        self.runs[self.count] = (start, start + len);
        self.count += 1;
    }

    fn mark_map(&mut self, start: usize, end: usize) {
        if self.map.is_empty() {
            self.map = vec![0; self.len.div_ceil(64)];
        }
        let mut position = start;
        while position < end {
            let bit = position % 64;
            let count = (64 - bit).min(end - position);
            self.map[position / 64] |= u64::MAX >> (64 - count) << bit;
            position += count;
        }
    }

    fn clear_others(mut self, data: &mut [u8]) {
        if self.map.is_empty() {
            let runs = &mut self.runs[..self.count];
            runs.sort_unstable();
            let mut position = 0;
            for (start, end) in runs.iter().copied() {
                if start > position {
                    data[position..start].fill(0);
                }
                position = position.max(end);
            }
            data[position..].fill(0);
            return;
        }
        for i in 0..self.count {
            let (start, end) = self.runs[i];
            self.mark_map(start, end);
        }
        for (used, bytes) in self.map.iter().zip(data.chunks_mut(64)) {
            if *used == 0 {
                bytes.fill(0);
            } else if *used != u64::MAX {
                for (i, byte) in bytes.iter_mut().enumerate() {
                    if used >> i & 1 == 0 {
                        *byte = 0;
                    }
                }
            }
        }
    }
}

impl Node {
    /// Mark what `check` has looked at and all numbers, the value at `start` is valid
    fn mark(&self, data: &[u8], start: usize, used: &mut Used) {
        if self.dense {
            return used.mark(start, self.size);
        }
        // the offset of an empty list has no meaning, so it could be old data as well
        let mark_list = |used: &mut Used, len| match len {
            0 => used.mark(start + 4, 4),
            _ => used.mark(start, 8),
        };
        match &self.kind {
            Kind::Any | Kind::Bool | Kind::Char | Kind::Enum(_) | Kind::Flags(_) => {
                unreachable!("dense")
            }
            Kind::String => {
                let (offset, len) = list(&data[start..]);
                mark_list(used, len);
                used.mark(start + if len == 0 { 0 } else { offset }, len);
            }
            Kind::List(element) => {
                let (offset, len) = list(&data[start..]);
                mark_list(used, len);
                if len > 0 && element.dense {
                    used.mark(start + offset, len * element.size);
                } else {
                    for i in 0..len {
                        element.mark(data, start + offset + i * element.size, used);
                    }
                }
            }
            Kind::Array(element, count) => {
                for i in 0..*count {
                    element.mark(data, start + i * element.size, used);
                }
            }
            Kind::Record(fields) => {
                for (position, field) in fields {
                    field.mark(data, start + position, used);
                }
            }
            Kind::Variant(position, cases) => {
                let tag = tag_size(cases.len());
                used.mark(start, tag);
                if let Some(payload) = &cases[raw(&data[start..], tag) as usize] {
                    payload.mark(data, start + position, used);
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

    /// Like [`Schema::check`]. If the value is valid everything which doesn't belong to it is set to
    /// zero: padding, the payload of other cases, and room between the parts. These bytes can
    /// contain previous contents of the buffer, or of the memory of the writer.
    pub fn check_and_clear(&self, buffer: &mut [u8]) -> bool {
        if !self.check(buffer) {
            return false;
        }
        let mut used = Used::new(buffer.len());
        self.0.mark(buffer, 0, &mut used);
        used.clear_others(buffer);
        true
    }
}
