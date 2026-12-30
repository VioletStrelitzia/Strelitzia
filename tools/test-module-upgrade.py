"""Check two trusted Linux Lite builds against one temporary state directory."""

import argparse
import json
import os
import subprocess
import tempfile
from hashlib import sha256
from pathlib import Path

KINDS = ("trajectory", "ssh")


def fingerprint(file):
    return sha256(file.read_bytes()).hexdigest()


def check(condition, detail):
    if not condition:
        raise ValueError(detail)


def test(root, old, current):
    env = dict(
        os.environ,
        HOME=str(root),
        XDG_STATE_HOME=str(root),
        XDG_CONFIG_HOME=str(root),
        GIT_CONFIG_NOSYSTEM="1",
        GIT_CONFIG_GLOBAL="/dev/null",
    )

    def run(folder, *args, success=True):
        result = subprocess.run(
            [folder / "violet-lite", *args],
            cwd=root,
            check=False,
            capture_output=True,
            text=True,
            env=env,
            timeout=15,
        )
        check((result.returncode == 0) == success, f"Unexpected result of {args[0]}")
        return result.stdout.strip()

    def state(folder):
        text = run(folder, "--modules")
        check(" Lite " in text, "Expected a Lite executable")
        return [kind for kind in KINDS if f"{kind}=Installed" in text]

    def bundle(folder, name):
        return folder / "modules" / f"{name}.vmod"

    check(not state(old) and not state(current), "Unexpected preinstalled modules")
    draft = root / "violet" / "pending.draft"
    draft.parent.mkdir(exist_ok=True)
    data = "未保存\r\n🪶".encode()
    draft.write_bytes(data)

    def verify_state_files():
        check(draft.read_bytes() == data, "Draft changed")
        for file, digest in previous.items():
            check(fingerprint(file) == digest, "Older installed file changed")

    same = [
        k
        for k in KINDS
        if fingerprint(bundle(old, k)) == fingerprint(bundle(current, k))
    ]
    version_change = run(old, "--version") != run(current, "--version")
    for kind in KINDS:
        run(old, "--install-module", kind, bundle(old, kind))
    check(state(old) == list(KINDS), "Old install failed")
    previous = {p: fingerprint(p) for p in draft.parent.rglob("*.so")}
    check(len(previous) == 2, "Expected separate installation records")
    shared = [] if version_change else same
    check(state(current) == shared, "Incorrect automatic module selection")
    for kind in KINDS:
        if kind not in same:
            run(current, "--install-module", kind, bundle(old, kind), success=False)
            run(old, "--install-module", kind, bundle(current, kind), success=False)
            verify_state_files()
        run(current, "--install-module", kind, bundle(current, kind))
    check(state(current) == list(KINDS), "New install failed")
    verify_state_files()
    for kind in KINDS:
        if kind not in shared:
            run(current, "--uninstall-module", kind)
    verify_state_files()
    check(state(current) == shared and state(old) == list(KINDS), "Lost an old module")
    return {
        "old": fingerprint(old / "violet-lite"),
        "current": fingerprint(current / "violet-lite"),
        "matching": list(KINDS),
        "mismatch_rejected": [k for k in KINDS if k not in same],
        "same_bytes": same,
        "retained_between_builds": shared,
        "separate_version_pins": version_change or not same,
        "draft_intact": True,
        "old_files_untouched": True,
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("old", type=Path)
    parser.add_argument("new", type=Path)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="violet-module-check-") as tmp:
        print(
            json.dumps(
                test(
                    Path(tmp),
                    args.old.resolve(strict=True),
                    args.new.resolve(strict=True),
                ),
                indent=2,
            )
        )
