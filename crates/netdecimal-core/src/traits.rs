//! The standard traits of [`Decimal`]: the comparison operators, the arithmetic operators, `Sum`, `Product`, `Default` and the `num-traits`
//! constants, plus the optional `serde` support.
//!
//! The operators follow Rust's integer operators: a result that does not fit, or a division by zero, **panics** (`attempt to
//! add with overflow`). The methods [`Decimal::try_add`] and friends, and [`Decimal::try_sum`], return the error instead.

use crate::{Decimal, Error};
use std::cmp::Ordering;
use std::iter::{Product, Sum};
use std::ops::{Add, AddAssign, Div, DivAssign, Mul, MulAssign, Rem, RemAssign, Sub, SubAssign};

impl Default for Decimal {
    /// Zero, with scale 0.
    fn default() -> Decimal {
        Decimal::ZERO
    }
}

impl PartialOrd for Decimal {
    /// The order of the values, `1.0` before `1.00`: two values of the same number are ordered by their scale, so that this order
    /// agrees with [`PartialEq`] (which tells `1.0` and `1.00` apart, as the bits do). [`Decimal::compare`] is the .NET
    /// `CompareTo`, where they are equal.
    ///
    /// There is no `Ord`: its `min`, `max` and `clamp` (by value) would hide the methods of the same names of `Decimal`, which
    /// take references and keep the .NET tie rules. Sort with `sort_by(Decimal::compare)` or `sort_by(|a, b| a.partial_cmp(b).unwrap())`.
    fn partial_cmp(&self, other: &Decimal) -> Option<Ordering> {
        Some(
            self.compare(other)
                .then_with(|| self.scale().cmp(&other.scale())),
        )
    }
}

macro_rules! binary_op {
    ($($trait:ident, $method:ident, $assign:ident, $assign_method:ident, $try:ident, $what:literal;)*) => {$(
        impl $trait for Decimal {
            type Output = Decimal;

            #[doc = concat!("`self ", $what, " rhs`.")]
            ///
            /// # Panics
            ///
            /// When the result does not fit in a decimal, or on a division by zero. Use the `try_` method to get an error.
            fn $method(self, rhs: Decimal) -> Decimal {
                self.$try(&rhs).unwrap_or_else(|e| panic!("attempt to {} a decimal: {e}", $what))
            }
        }
        impl $trait<&Decimal> for Decimal {
            type Output = Decimal;
            fn $method(self, rhs: &Decimal) -> Decimal {
                $trait::$method(self, *rhs)
            }
        }
        impl $trait<Decimal> for &Decimal {
            type Output = Decimal;
            fn $method(self, rhs: Decimal) -> Decimal {
                $trait::$method(*self, rhs)
            }
        }
        impl $trait<&Decimal> for &Decimal {
            type Output = Decimal;
            fn $method(self, rhs: &Decimal) -> Decimal {
                $trait::$method(*self, *rhs)
            }
        }
        impl $assign for Decimal {
            fn $assign_method(&mut self, rhs: Decimal) {
                *self = $trait::$method(*self, rhs);
            }
        }
        impl $assign<&Decimal> for Decimal {
            fn $assign_method(&mut self, rhs: &Decimal) {
                *self = $trait::$method(*self, *rhs);
            }
        }
    )*};
}

binary_op! {
    Add, add, AddAssign, add_assign, try_add, "add";
    Sub, sub, SubAssign, sub_assign, try_sub, "subtract";
    Mul, mul, MulAssign, mul_assign, try_mul, "multiply";
    Div, div, DivAssign, div_assign, try_div, "divide";
    Rem, rem, RemAssign, rem_assign, try_rem, "take the remainder of";
}

impl Sum for Decimal {
    /// The sum of the values (zero for none), added in order so the scale is the largest scale seen.
    ///
    /// # Panics
    ///
    /// When a partial sum does not fit. [`Decimal::try_sum`] returns the error instead.
    fn sum<I: Iterator<Item = Decimal>>(iter: I) -> Decimal {
        iter.fold(Decimal::ZERO, |a, b| a + b)
    }
}

impl<'a> Sum<&'a Decimal> for Decimal {
    fn sum<I: Iterator<Item = &'a Decimal>>(iter: I) -> Decimal {
        iter.copied().sum()
    }
}

impl Product for Decimal {
    /// The product of the values (one for none).
    ///
    /// # Panics
    ///
    /// When a partial product does not fit. [`Decimal::try_product`] returns the error instead.
    fn product<I: Iterator<Item = Decimal>>(iter: I) -> Decimal {
        iter.fold(Decimal::ONE, |a, b| a * b)
    }
}

impl<'a> Product<&'a Decimal> for Decimal {
    fn product<I: Iterator<Item = &'a Decimal>>(iter: I) -> Decimal {
        iter.copied().product()
    }
}

impl Decimal {
    /// The sum of the values, or [`Error::Overflow`] as soon as a partial sum does not fit. Zero for no value.
    ///
    /// ```
    /// use netdecimal_core::Decimal;
    /// let v = ["0.10", "0.20", "1"].map(|t| t.parse::<Decimal>().unwrap());
    /// assert_eq!(Decimal::try_sum(v)?.to_string(), "1.30");
    /// assert!(Decimal::try_sum([Decimal::MAX, Decimal::ONE]).is_err());
    /// # Ok::<(), netdecimal_core::Error>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`Error::Overflow`] when a partial sum does not fit.
    pub fn try_sum<I: IntoIterator<Item = Decimal>>(values: I) -> Result<Decimal, Error> {
        values
            .into_iter()
            .try_fold(Decimal::ZERO, |a, b| a.try_add(&b))
    }

    /// The product of the values, or [`Error::Overflow`] as soon as a partial product does not fit. One for no value.
    ///
    /// # Errors
    ///
    /// [`Error::Overflow`] when a partial product does not fit.
    pub fn try_product<I: IntoIterator<Item = Decimal>>(values: I) -> Result<Decimal, Error> {
        values
            .into_iter()
            .try_fold(Decimal::ONE, |a, b| a.try_mul(&b))
    }
}

impl num_traits::Zero for Decimal {
    fn zero() -> Decimal {
        Decimal::ZERO
    }
    fn is_zero(&self) -> bool {
        self.mantissa() == 0
    }
}

impl num_traits::One for Decimal {
    fn one() -> Decimal {
        Decimal::ONE
    }
}

#[cfg(feature = "serde")]
mod serde_impl {
    use crate::Decimal;
    use serde::de::{self, Visitor};
    use serde::{Deserialize, Deserializer, Serialize, Serializer};
    use std::fmt;

    impl Serialize for Decimal {
        /// A string with the scale kept (`"1.50"`): a JSON number would go through a double in most readers and lose digits.
        fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
            serializer.collect_str(self)
        }
    }

    struct DecimalVisitor;

    impl Visitor<'_> for DecimalVisitor {
        type Value = Decimal;

        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("a decimal as a string or an integer")
        }

        fn visit_str<E: de::Error>(self, text: &str) -> Result<Decimal, E> {
            text.parse().map_err(E::custom)
        }

        fn visit_i64<E: de::Error>(self, v: i64) -> Result<Decimal, E> {
            Ok(Decimal::from(v))
        }

        fn visit_u64<E: de::Error>(self, v: u64) -> Result<Decimal, E> {
            Ok(Decimal::from(v))
        }

        fn visit_i128<E: de::Error>(self, v: i128) -> Result<Decimal, E> {
            Decimal::try_from(v).map_err(E::custom)
        }

        fn visit_u128<E: de::Error>(self, v: u128) -> Result<Decimal, E> {
            i128::try_from(v)
                .map_err(E::custom)
                .and_then(|v| self.visit_i128(v))
        }
        // A float is refused (the default `visit_f64` errors): it has already lost the digits this crate exists to keep.
    }

    impl<'de> Deserialize<'de> for Decimal {
        /// Reads a string (`"1.50"`, any syntax of `FromStr`) or an integer. A float is an error.
        fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Decimal, D::Error> {
            deserializer.deserialize_any(DecimalVisitor)
        }
    }
}
