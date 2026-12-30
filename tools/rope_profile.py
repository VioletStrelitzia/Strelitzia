"""Trial alternate Ropey leaf sizes without editing registry sources."""

import hashlib
import json
import sys
import tarfile
import tempfile
import tomllib
from pathlib import Path


def tune(config, archives, size, share=False):
    if size == 1024 and not share:
        return config
    if size not in (1024, 2048, 4096):
        raise ValueError("Expected 1024, 2048 or 4096")
    code = Path(__file__).with_name("leaf_cache.rs").read_bytes() if share else b""
    key = hashlib.sha256(Path(__file__).read_bytes() + code).hexdigest()[:12]
    dest = config.parent / f"rope-{size}-{key}"
    if (dest / "config.toml").exists():
        return dest / "config.toml"
    original = config.parent / "Cargo.lock"
    lock = original.read_text(encoding="utf-8")
    (pkg,) = (p for p in tomllib.loads(lock)["package"] if p["name"] == "ropey")
    name = "ropey-" + pkg["version"]
    archive = next(
        path
        for path in archives.glob(f"*/{name}.crate")
        if hashlib.sha256(path.read_bytes()).hexdigest() == pkg["checksum"]
    )
    marker = "".join(f'{k} = "{pkg[k]}"\n' for k in ("name", "version", "source", "checksum"))
    if lock.count(marker) != 1:
        raise ValueError("Unexpected Ropey lock entry")
    lock = lock.replace(marker, marker.split("source = ")[0])
    with tempfile.TemporaryDirectory(dir=config.parent) as tmp:
        stage = Path(tmp)
        with tarfile.open(archive) as data:
            data.extractall(stage, filter="data")
        path = stage / name / "src/tree/mod.rs"
        text = path.read_text(encoding="utf-8")
        key = "const TARGET_TOTAL_SIZE: usize = 1024;"
        if text.count(key) != 1:
            raise ValueError("Incompatible Ropey node representation")
        path.write_text(text.replace(key, key.replace("1024", str(size))), encoding="utf-8")
        if share:
            builder = stage / name / "src/rope_builder.rs"
            before = builder.read_text(encoding="utf-8")
            items = [
                (
                    "        let mut chunk = chunk;",
                    """        let mut chunk = chunk;
        let mut violet_cache = if is_last_chunk && chunk.len() >= 64 << 10 {
            vec![None;64]
        } else {
            Vec::new()
        };""",
                ),
                (
                    "self.append_leaf_node(Arc::new(Node::Leaf(NodeText::from_str(s))));",
                    "self.append_leaf_node(violet_leaf(&mut violet_cache, s));",
                ),
            ]
            for old, new in items:
                if before.count(old) != 1:
                    raise ValueError("Unexpected Ropey construction path")
                before = before.replace(old, new)
            builder.write_text(before + "\n" + code.decode(), encoding="utf-8")
        (stage / "Cargo.lock").write_text(lock, encoding="utf-8")
        settings = config.read_text(encoding="utf-8").replace(
            json.dumps(str(original)), json.dumps(str(dest / "Cargo.lock"))
        )
        settings = settings.replace(
            "[patch.crates-io]\n", f"[patch.crates-io]\nropey.path = {json.dumps(str(dest / name))}\n"
        )
        (stage / "config.toml").write_text(settings, encoding="utf-8")
        try:
            stage.rename(dest)
        except OSError:
            if not (dest / "config.toml").exists():
                raise
    return dest / "config.toml"


if __name__ == "__main__":
    print(tune(Path(sys.argv[1]), Path(sys.argv[2]), int(sys.argv[3]), sys.argv[4] == "1"))
