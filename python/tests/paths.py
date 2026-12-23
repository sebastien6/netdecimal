"""Where the repository keeps what the tests read: the vectors recorded from .NET and the tools."""

from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
TESTDATA = REPO / "testdata" / "dotnet"  # recorded from real .NET, shared by the Python, TypeScript and Rust tests
TOOLS = REPO / "tools"
