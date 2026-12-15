#!/usr/bin/env python3
"""Enforce shellcraft's release binary size and hot-path latency budgets."""

import os
import statistics
import subprocess
import sys
import tempfile
import time
from pathlib import Path

BIN = Path(os.environ.get("SHELLCRAFT_BIN", "target/release/shellcraft")).resolve()
MAX_BYTES = int(os.environ.get("SHELLCRAFT_MAX_BYTES", str(10 * 1024 * 1024)))
MAX_PROMPT_NET_MS = float(os.environ.get("SHELLCRAFT_MAX_PROMPT_NET_MS", "5.0"))
RUNS = int(os.environ.get("SHELLCRAFT_BENCH_RUNS", "25"))


def median_ms(cmd: list[str], env: dict[str, str], runs: int) -> float:
    subprocess.run(cmd, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, env=env, check=True)
    samples = []
    for _ in range(runs):
        t0 = time.perf_counter()
        subprocess.run(cmd, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, env=env, check=True)
        samples.append((time.perf_counter() - t0) * 1000.0)
    return statistics.median(samples)


def main() -> int:
    if not BIN.is_file():
        print(f"error: binary not found at {BIN} (run `cargo build --release`)", file=sys.stderr)
        return 1

    size = BIN.stat().st_size
    size_mb = size / (1024 * 1024)
    print(f"binary size: {size} bytes ({size_mb:.2f} MB; budget <= {MAX_BYTES / (1024 * 1024):.2f} MB)")
    failed = False
    if size > MAX_BYTES:
        print("FAIL: binary size exceeds budget", file=sys.stderr)
        failed = True

    with tempfile.TemporaryDirectory(prefix="sc-budget-") as tmp:
        env = os.environ.copy()
        env.pop("SHELLCRAFT_CONFIG", None)
        env["HOME"] = tmp
        env["XDG_CONFIG_HOME"] = f"{tmp}/cfg"
        env["XDG_CACHE_HOME"] = f"{tmp}/cache"
        env["XDG_DATA_HOME"] = f"{tmp}/data"
        env["SHELLCRAFT_OFFLINE"] = "1"

        subprocess.run([str(BIN), "init"], env=env, check=True, stdout=subprocess.DEVNULL)
        subprocess.run([str(BIN), "apply", "--shell", "zsh"], env=env, check=True, stdout=subprocess.DEVNULL)

        prompt_ms = median_ms([str(BIN), "prompt", "--shell", "zsh"], env, RUNS)
        base_ms = median_ms([str(BIN), "path"], env, RUNS)
        net_ms = max(0.0, prompt_ms - base_ms)
        print(
            f"prompt render: {net_ms:.2f} ms net ({prompt_ms:.2f} ms total - {base_ms:.2f} ms base; "
            f"budget <= {MAX_PROMPT_NET_MS:.2f} ms)"
        )
        if net_ms > MAX_PROMPT_NET_MS:
            print("FAIL: prompt render exceeds budget", file=sys.stderr)
            failed = True

    return 1 if failed else 0


if __name__ == "__main__":
    raise SystemExit(main())
