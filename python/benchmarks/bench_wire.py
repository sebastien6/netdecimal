"""dumps/loads of a 10,000-row answer: netdecimal.wire against plain orjson (synthetic rows)."""
import time

import orjson

from netdecimal import NetDecimal
from netdecimal.wire import dumps, loads

rows = [{"Id": i, "Code": f"EX{i:06d}", "Name": f"Centre operationnel numero {i}", "Parent": i % 7, "Updated": "2026-12-01T10:00:00",
         "Active": True, "Note": None, "Weight": 12.5, "Label": f"C{i}", "Group": i // 3, "Amount": NetDecimal(f"{i}.50")} for i in range(10000)]
plain = [{k: v for k, v in r.items() if k != "Amount"} for r in rows]


def best(fn, arg, n=15):
    t = []
    for _ in range(n):
        s = time.perf_counter()
        fn(arg)
        t.append(time.perf_counter() - s)
    return min(t) * 1000


out = dumps(rows)
print(f"payload {len(out) / 1e6:.2f} MB")
print(f"dumps  netdecimal.wire (with NetDecimal): {best(dumps, rows):6.2f} ms")
print(f"dumps  netdecimal.wire (no decimal)     : {best(dumps, plain):6.2f} ms")
print(f"dumps  orjson (no decimal)              : {best(orjson.dumps, plain):6.2f} ms")
print(f"loads  netdecimal.wire (exact decimals) : {best(loads, out):6.2f} ms")
print(f"loads  orjson (floats, not exact)       : {best(orjson.loads, out):6.2f} ms")
