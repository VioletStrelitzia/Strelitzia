"""Keep package rebuilds distinct without changing the application version or ABI."""
from pathlib import Path
import tomllib

ROOT = Path(__file__).resolve().parents[1]
VERSION = tomllib.loads((ROOT / "Cargo.toml").read_text("utf-8"))["workspace"]["package"]["version"]
ORIGINAL = f"Strelitzia-{VERSION}"
STEM = ORIGINAL + ("-r2" if VERSION == "0.2.7" else "")
