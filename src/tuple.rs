//! `tuple`: like a record, but without names. Rust doesn't specify the layout of its tuples.
use crate::{schema, Checker, Creator, Error, Flat, View};
use std::fmt::Debug;
use std::mem::offset_of;

trait Offsets: Copy {
    const OFFSETS: &'static [usize];
}

#[allow(private_bounds)]
impl<'a, T: Offsets> Creator<'a, T> {
    fn element<'s, U: Copy>(
        &'s mut self,
        index: usize,
        f: impl FnOnce(Creator<'s, U>) -> Result<View<'s, U>, Error>,
    ) -> Result<(), Error> {
        self.field(index as u32, T::OFFSETS[index], f)
    }
}

macro_rules! tuples {
    ($($name:ident($($field:ident: $t:ident = $index:tt $set:ident),*) $count:literal;)*) => {$(
        /// Elements of a tuple
        #[derive(Copy, Clone)]
        #[repr(C)]
        #[allow(dead_code)]
        pub struct $name<$($t: Copy),*> {
            $($field: $t),*
        }

        impl<$($t: Copy),*> Offsets for $name<$($t),*> {
            const OFFSETS: &'static [usize] = &[$(offset_of!(Self, $field)),*];
        }

        impl<'a, $($t: Copy),*> View<'a, $name<$($t),*>> {
            /// all elements
            pub fn get(&self) -> ($(View<'a, $t>,)*) {
                let offsets = <$name<$($t),*> as Offsets>::OFFSETS;
                ($(self.field(offsets[$index]),)*)
            }
        }

        impl<$($t: Flat),*> Flat for $name<$($t),*> {
            const ALWAYS_VALID: bool = $($t::ALWAYS_VALID)&&*;
            fn check(view: View<'_, Self>, checker: &mut Checker) -> bool {
                let elements = view.get();
                $(checker.nested(elements.$index))&&*
            }
            fn schema(out: &mut Vec<u8>) {
                out.extend([schema::RECORD, $count]);
                $($t::schema(out);)*
            }
        }

        impl<'a, $($t: Copy),*> Debug for View<'a, $name<$($t),*>>
        where
            $(View<'a, $t>: Debug),*
        {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                let elements = self.get();
                f.debug_tuple("")$(.field(&elements.$index))*.finish()
            }
        }

        /// Write the elements in place, each of them once
        impl<'a, $($t: Copy),*> Creator<'a, $name<$($t),*>> {
            $(
                pub fn $set<'s>(
                    &'s mut self,
                    f: impl FnOnce(Creator<'s, $t>) -> Result<View<'s, $t>, Error>,
                ) -> Result<(), Error> {
                    self.element($index, f)
                }
            )*
            pub fn finish(self) -> Result<View<'a, $name<$($t),*>>, Error> {
                self.finish_fields($count)
            }
        }
    )*};
}

tuples! {
    Tuple1(f0: A = 0 set_0) 1;
    Tuple2(f0: A = 0 set_0, f1: B = 1 set_1) 2;
    Tuple3(f0: A = 0 set_0, f1: B = 1 set_1, f2: C = 2 set_2) 3;
    Tuple4(f0: A = 0 set_0, f1: B = 1 set_1, f2: C = 2 set_2, f3: D = 3 set_3) 4;
    Tuple5(f0: A = 0 set_0, f1: B = 1 set_1, f2: C = 2 set_2, f3: D = 3 set_3, f4: E = 4 set_4) 5;
    Tuple6(f0: A = 0 set_0, f1: B = 1 set_1, f2: C = 2 set_2, f3: D = 3 set_3, f4: E = 4 set_4, f5: F = 5 set_5) 6;
    Tuple7(f0: A = 0 set_0, f1: B = 1 set_1, f2: C = 2 set_2, f3: D = 3 set_3, f4: E = 4 set_4, f5: F = 5 set_5, f6: G = 6 set_6) 7;
    Tuple8(f0: A = 0 set_0, f1: B = 1 set_1, f2: C = 2 set_2, f3: D = 3 set_3, f4: E = 4 set_4, f5: F = 5 set_5, f6: G = 6 set_6, f7: H = 7 set_7) 8;
    Tuple9(f0: A = 0 set_0, f1: B = 1 set_1, f2: C = 2 set_2, f3: D = 3 set_3, f4: E = 4 set_4, f5: F = 5 set_5, f6: G = 6 set_6, f7: H = 7 set_7, f8: I = 8 set_8) 9;
    Tuple10(f0: A = 0 set_0, f1: B = 1 set_1, f2: C = 2 set_2, f3: D = 3 set_3, f4: E = 4 set_4, f5: F = 5 set_5, f6: G = 6 set_6, f7: H = 7 set_7, f8: I = 8 set_8, f9: J = 9 set_9) 10;
    Tuple11(f0: A = 0 set_0, f1: B = 1 set_1, f2: C = 2 set_2, f3: D = 3 set_3, f4: E = 4 set_4, f5: F = 5 set_5, f6: G = 6 set_6, f7: H = 7 set_7, f8: I = 8 set_8, f9: J = 9 set_9, f10: K = 10 set_10) 11;
    Tuple12(f0: A = 0 set_0, f1: B = 1 set_1, f2: C = 2 set_2, f3: D = 3 set_3, f4: E = 4 set_4, f5: F = 5 set_5, f6: G = 6 set_6, f7: H = 7 set_7, f8: I = 8 set_8, f9: J = 9 set_9, f10: K = 10 set_10, f11: L = 11 set_11) 12;
    Tuple13(f0: A = 0 set_0, f1: B = 1 set_1, f2: C = 2 set_2, f3: D = 3 set_3, f4: E = 4 set_4, f5: F = 5 set_5, f6: G = 6 set_6, f7: H = 7 set_7, f8: I = 8 set_8, f9: J = 9 set_9, f10: K = 10 set_10, f11: L = 11 set_11, f12: M = 12 set_12) 13;
    Tuple14(f0: A = 0 set_0, f1: B = 1 set_1, f2: C = 2 set_2, f3: D = 3 set_3, f4: E = 4 set_4, f5: F = 5 set_5, f6: G = 6 set_6, f7: H = 7 set_7, f8: I = 8 set_8, f9: J = 9 set_9, f10: K = 10 set_10, f11: L = 11 set_11, f12: M = 12 set_12, f13: N = 13 set_13) 14;
    Tuple15(f0: A = 0 set_0, f1: B = 1 set_1, f2: C = 2 set_2, f3: D = 3 set_3, f4: E = 4 set_4, f5: F = 5 set_5, f6: G = 6 set_6, f7: H = 7 set_7, f8: I = 8 set_8, f9: J = 9 set_9, f10: K = 10 set_10, f11: L = 11 set_11, f12: M = 12 set_12, f13: N = 13 set_13, f14: O = 14 set_14) 15;
    Tuple16(f0: A = 0 set_0, f1: B = 1 set_1, f2: C = 2 set_2, f3: D = 3 set_3, f4: E = 4 set_4, f5: F = 5 set_5, f6: G = 6 set_6, f7: H = 7 set_7, f8: I = 8 set_8, f9: J = 9 set_9, f10: K = 10 set_10, f11: L = 11 set_11, f12: M = 12 set_12, f13: N = 13 set_13, f14: O = 14 set_14, f15: P = 15 set_15) 16;
}
