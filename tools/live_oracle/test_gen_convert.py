
import random

import pytest

from gen_convert import (
    KINDS,
    generate_lines,
    generate_values,
    parse_args,
)


def test_generation_is_deterministic() -> None:
    first = list(generate_values(100, random.Random(42)))
    second = list(generate_values(100, random.Random(42)))

    assert first == second


def test_different_seeds_produce_different_sequences() -> None:
    first = list(generate_values(100, random.Random(42)))
    second = list(generate_values(100, random.Random(43)))

    assert first != second


@pytest.mark.parametrize("count", [0, 1, 10, 100])
def test_generation_count(count: int) -> None:
    values = list(generate_values(count, random.Random(42)))

    assert len(values) == count


def test_every_value_is_emitted_for_every_kind() -> None:
    count = 10

    lines = list(generate_lines(count, random.Random(42)))

    assert len(lines) == count * len(KINDS)

    for index in range(count):
        group = lines[index * len(KINDS):(index + 1) * len(KINDS)]

        decimal_values = set()

        for line, kind in zip(group, KINDS):
            prefix, actual_kind, decimal_text = line.rstrip("\n").split("|")

            assert prefix == "conv"
            assert actual_kind == kind

            decimal_values.add(decimal_text)

        assert len(decimal_values) == 1


def test_seed_defaults_to_one() -> None:
    args = parse_args(["100"])

    assert args.count == 100
    assert args.seed == 1


def test_positional_seed() -> None:
    args = parse_args(["100", "42"])

    assert args.seed == 42


def test_named_seed() -> None:
    args = parse_args(["100", "--seed", "42"])

    assert args.seed == 42


def test_negative_count_is_rejected() -> None:
    with pytest.raises(SystemExit):
        parse_args(["-1"])


def test_duplicate_seed_arguments_are_rejected() -> None:
    with pytest.raises(SystemExit):
        parse_args(["100", "42", "--seed", "43"])
