# Test data recorded from real .NET

Every file under `dotnet/` holds inputs and the answers of a real .NET `System.Decimal` (or Newtonsoft.Json) run, so the Python,
TypeScript and Rust tests can replay them without .NET. They are the proof of parity: **do not edit them by hand**; record them again
with the generator and oracle named below, and review the diff as a change of the specification.

| File | Recorded with | Replayed by |
|---|---|---|
| `vector-inputs.txt.gz`, `vector-expected-dotnet.txt.gz` | netdecimal-bench `tools/live_oracle` (`gen.py`), .NET 8 | `python/tests/test_vectors.py`, `node/test/vectors.test.ts` |
| `member_vectors.txt.gz` | netdecimal-bench `tools/live_oracle` (`gen_members.py`) | `test_members.py`, `members.test.ts` |
| `bits_vectors.txt.gz` | netdecimal-bench `tools/live_oracle` (`gen_bits.py`) | `test_bits.py`, `bits.test.ts` |
| `convert_vectors.txt.gz` | netdecimal-bench `tools/live_oracle` (`gen_convert.py`, `compare_convert.py --record`) | `test_convert.py`, `convert.test.ts` |
| `parse_vectors.txt.gz` | netdecimal-bench `tools/live_oracle` (`gen_parse.py`, `compare_parse.py --record`) | `test_parse.py`, `parse.test.ts` |
| `parse_styles_vectors.txt.gz` | netdecimal-bench `tools/live_oracle` (`gen_styles.py`, `compare_styles.py --record`; ICU 74) | `test_number_styles.py`, `number_styles.test.ts` |
| `round_vectors.txt.gz` | netdecimal-bench `tools/live_oracle` (`gen_round.py`) | `test_round_modes.py`, `round_modes.test.ts` |
| `from_double_vectors.txt.gz`, `from_double_exact_vectors.txt.gz` | netdecimal-bench `tools/live_oracle` (`gen_double.py`) | `test_from_double.py` |
| `from_single_vectors.txt.gz`, `from_single_exact_vectors.txt.gz` | netdecimal-bench `tools/live_oracle` (`gen_single.py`) | `test_from_single.py`, `vectors.test.ts` |
| `wire_double_core3_vectors.txt.gz` | netdecimal-bench `tools/wire_oracle` (`gen_core3.py`, run on .NET Core 3.1.32 and on 5.0.17) | `test_wire_dotnet.py`, `vectors.test.ts` |
| `decimal_members_by_version.tsv` | netdecimal-bench `tools/members` (reflection on .NET Core 3.1.32, 5.0.17, 6.0.36, 7.0.20, 8.0.34, 9.0.23, 10.0.16, 11.0.1) | `test_dotnet_members.py` |
| `wire-dotnet.tsv.gz` | netdecimal-bench `tools/wire_oracle` (Newtonsoft.Json 13) | `test_wire_dotnet.py` |
| `wire-stj-dotnet.tsv.gz` | netdecimal-bench `tools/stj_oracle` (`record.py`; System.Text.Json on .NET 8, with the answers of .NET 3.1 where they differ) | `crates/netdecimal-core/tests/stj_vectors.rs` |
| `read-stj-dotnet.tsv.gz` | netdecimal-bench `tools/stj_oracle` (`record_read.py`; `Utf8JsonReader` on .NET 8: input bytes and the events it read) | `crates/netdecimal-core/tests/stj_read_vectors.rs`, `python/tests/test_wire_dotnet.py`, `node/test/vectors.test.ts` |

Package-specific records stay with their package: `python/tests/data/` (API snapshot, performance baseline) and `node/test/data/`
(API snapshot).
