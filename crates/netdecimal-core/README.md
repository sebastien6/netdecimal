# netdecimal-core

The arithmetic of the .NET `System.Decimal` in safe Rust, with no Python dependency and no `unsafe` code.

A .NET decimal is a sign, a 96-bit integer magnitude and a scale from 0 to 28. Every operation computes the exact result, then fits it to that representation: scale capped at 28, 96-bit range (overflow is an error), half-to-even rounding of digits that do not fit, scale of the operands kept (`1.50 * 2 == 3.00`), trailing zeros of a quotient removed.

```toml
[dependencies]
netdecimal-core = "1"
```

`Decimal` is a small `Copy` value type. Arithmetic is fallible (`try_add`, `try_sub`, `try_mul`, `try_div`, `try_rem`) and returns `Result<Decimal, Error>`; there is also `round`, `trunc`, `floor`, `ceil`, `compare`, `FromStr` and `Display`.

```rust
use netdecimal_core::{Decimal, MidpointRounding};

let price: Decimal = "1.50".parse()?;
let total = price.try_mul(&Decimal::from(2))?;
assert_eq!(total.to_string(), "3.00");          // the scale of the operands is kept

let third = Decimal::from(1).try_div(&Decimal::from(3))?;
assert_eq!(third.to_string(), "0.3333333333333333333333333333");

let r = "2.5".parse::<Decimal>()?.round(0, MidpointRounding::ToEven);
assert_eq!(r.to_string(), "2");                 // Math.Round default: half to even
# Ok::<(), netdecimal_core::Error>(())
```

`Decimal` implements `Eq`, `Hash` and `PartialOrd`, but not `Ord`: `1.5` and `1.50` are the same number but different values (the scale is part of the value), so `<` puts `1.5` before `1.50`. Compare numerically, as .NET `CompareTo` does, with `Decimal::compare`. (`Ord` would also hide the `min`, `max` and `clamp` methods of `Decimal`, which take references and keep the .NET tie rules.)

The operators `+ - * / %` (and `+=` and the others), `Sum` and `Product` work like the integer ones: a result that does not fit, or a division by zero, panics. `try_add`, `try_sum` and the other `try_` methods return the error. `Default`, `num_traits::Zero` and `One` are there too.

The feature `serde` (`netdecimal-core = { version = "1", features = ["serde"] }`) writes a `Decimal` as a string with its scale (`"1.50"`) and reads a string or an integer, never a float.

See the [crate documentation](https://docs.rs/netdecimal-core) for the representation, the division rules and the known differences from .NET.

The same core powers the `netdecimal` packages for [Python](https://pypi.org/project/netdecimal/) and [Node](https://www.npmjs.com/package/netdecimal). Source, tests recorded from a real .NET runtime and benchmarks: <https://github.com/sebastien6/netdecimal>.

Licensed under the Apache License 2.0.
