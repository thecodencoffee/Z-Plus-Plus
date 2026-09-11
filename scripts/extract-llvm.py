"""Extract a minimal verified LLVM backend without executing an installer."""
import hashlib
import pathlib
import shutil
import sys
import tarfile

archive = pathlib.Path(sys.argv[1])
destination = pathlib.Path(sys.argv[2]).resolve()
expected = "f229769f11d6a6edc8ada599c0cda964b7dee6ab1a08c6cf9dd7f513e85b107f"
with archive.open("rb") as stream:
    assert hashlib.file_digest(stream, "sha256").hexdigest() == expected, "LLVM checksum mismatch"
destination.mkdir(parents=True, exist_ok=True)
with tarfile.open(archive, "r|xz") as bundle:
    for member in bundle:
        path = pathlib.PurePosixPath(member.name)
        if not member.isfile():
            continue
        if (path.parent.name == "bin" and (path.name in {"clang.exe", "lld-link.exe", "lld.exe"} or path.suffix == ".dll")) or path.name.startswith("LICENSE"):
            target = destination / path.name
            with bundle.extractfile(member) as source, target.open("wb") as output:
                shutil.copyfileobj(source, output)
            print(path.name, member.size, flush=True)
assert (destination / "clang.exe").is_file(), "clang missing from distribution"
assert (destination / "lld-link.exe").is_file(), "LLD missing from distribution"
