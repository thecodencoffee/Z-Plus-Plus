"""Paired Linux release measurements. Provide old and new frontend and driver executables."""

import argparse
import json
import os
from pathlib import Path
import re
import statistics
import subprocess
import tempfile
import time


def sample(command):
    start = time.monotonic_ns()
    output = subprocess.check_output(command)
    elapsed = (time.monotonic_ns() - start) / 1e6
    # Sample memory separately. wait4 on Python's own child can include
    # the interpreter's pre-exec RSS, obscuring small native programs.
    with tempfile.NamedTemporaryFile() as rss:
        if "build" in command:
            Path(command[-1]).unlink()
        subprocess.run([os.environ.get("GNU_TIME", "/usr/bin/time"), "-f", "%M",
                        "-o", rss.name, *command], stdout=subprocess.DEVNULL, check=True)
        if "build" in command:
            Path(command[-1]).unlink()
        return elapsed, int(rss.read()), output


def compare(name, commands):
    rows = [[], []]
    for iteration in range(13):
        for side in (iteration % 2, 1 - iteration % 2):
            ms, rss, output = sample(commands[side])
            row = {"wall_ms": ms, "peak_kib": rss}
            if name == "frontend":
                stages = re.findall(rb"^([\w /]+): (\d+) us$", output, re.M)
                if len(stages) != 5:
                    raise ValueError(output)
                row.update({key.decode() + "_us": int(value) for key, value in stages})
            if name == "native" and output != b"153\n":
                raise ValueError(output)
            if iteration:
                rows[side].append(row)
    stats = {}
    for key in rows[0][0]:
        values = [[row[key] for row in side] for side in rows]
        old, new = map(statistics.median, values)
        stats[key] = dict(median=[old, new], variance=list(map(statistics.variance, values)),
                          delta=new - old, percent=100 * (new - old) / old if old else None)
    return dict(name=name, samples=rows, stats=stats)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("frontend", nargs=2, type=Path)
    parser.add_argument("driver", nargs=2, type=Path)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as folder:
        source = Path(folder) / "large.hydro"
        source.write_text("Let sample be 0.\n" + "Set sample to sample + 1.\n" * 20000)
        programs = [Path(folder) / str(i) for i in range(2)]
        for driver, program in zip(args.driver, programs):
            subprocess.run([driver, "build", "main.hydro", "-o", program], check=True)
        results = [compare("frontend", [[x] for x in args.frontend]),
                   compare("check", [[x, "check", source] for x in args.driver]),
                   compare("build", [[x, "build", "main.hydro", "-o", Path(folder) / "linked"]
                                     for x in args.driver]),
                   compare("native", [[x] for x in programs])]
        print(json.dumps(results, indent=2))


if __name__ == "__main__":
    main()
