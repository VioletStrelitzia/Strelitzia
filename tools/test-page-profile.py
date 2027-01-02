"""Check the paired image type and shader on each native CI host."""

import os
import shutil
from pathlib import Path
import subprocess
import sys
import tempfile
import tomllib

import jpeg_profile
from page_profile import ROOT, prepare


def image_shader(config, windows):
    # The final Cargo config can sit below several independent overlays.
    # Follow the active package path, never guess from the last patch's cwd.
    packages = tomllib.loads(config.read_text("utf-8"))["patch"]["crates-io"]
    renderer = "gpui_renderer_d3d11" if windows else "gpui_renderer_wgpu"
    filename = "shaders.hlsl" if windows else "shaders.wgsl"
    source = Path(packages[renderer]["path"]) / "src" / filename
    if "input.luma" not in source.read_text("utf-8"):
        raise ValueError(f"Missing luminance sampling in {renderer}")
    return source


def main():
    os.chdir(ROOT)
    windows = os.name == "nt"
    if os.getenv("GPUI_SHADERS_DIR") or os.getenv("VIOLET_PDF_BGRA"):
        raise RuntimeError("Use the native shader compiler and default surface format")
    target = Path(os.getenv("CARGO_TARGET_DIR", ROOT / "target")).resolve()
    if windows:
        from windows import build

        home = Path(os.getenv("CARGO_HOME", Path.home() / ".cargo"))
        config = prepare(build.prepare(target, home / "registry/cache"), windows=True)
    else:
        import font_profile
        import gpui

        subprocess.run([sys.executable, "-B", "tools/test-font-profile.py"], check=True)
        config = font_profile.prepare(prepare(gpui.prepare()))

    config = jpeg_profile.prepare(config)
    source = image_shader(config, windows)

    def cargo(action, *flags, **env):
        subprocess.run(
            ["cargo", "--config", config, action, "--offline", "--locked", *flags],
            env={**os.environ, **env}, check=True,
        )

    cargo("test", "-p", "violet-document", "--lib", "syntax::")
    cargo("test", "-p", "violet-editor", "-p", "violet-app", "--lib", "--bins", "gray")
    if windows:
        # Read back both paths from the production vertex/fragment pair. Use
        # the release optimization flags even when the Rust host is debug.
        with tempfile.TemporaryDirectory() as shaders:
            for suffix, stage in (("vs", "vertex"), ("ps", "fragment")):
                output = Path(shaders) / f"image-{suffix}.cso"
                subprocess.run(
                    [os.environ["GPUI_FXC_PATH"], "/nologo", "/O3", "/T", f"{suffix}_4_1",
                     "/E", f"polychrome_sprite_{stage}", "/Fo", output, source],
                    check=True,
                )
            cargo("test", "-p", "violet-app", "--test", "reader_windows",
                  "--", "--ignored", "--nocapture", STRELITZIA_SHADER_TEST=shaders)
    else:
        with tempfile.TemporaryDirectory() as stage:
            executable = target / "debug/violet"
            baseline = Path(stage) / "stock"
            subprocess.run(["cargo", "build", "--locked", "--offline", "-p",
                            "violet-app", "--bin", "violet"], check=True)
            shutil.copy2(executable, baseline)
            cargo("test", "-p", "violet-app", "--bin", "violet", "rotated_tiles",
                  "--", "--ignored")
            cargo("build", "-p", "violet-app", "--bin", "violet")
            subprocess.run([sys.executable, "-B", "tools/lab/font_equivalence.py",
                            baseline, executable], check=True)
        for args in ([], ["--uploads"]):
            subprocess.run(
                ["xvfb-run", "-a", "-s", "-screen 0 1440x1000x24 -noreset -nolisten tcp",
                 sys.executable, "-B", "tools/lab/page_surfaces.py", executable, *args],
                check=True, env={**os.environ, "DBUS_SESSION_BUS_ADDRESS": "unix:path=/nonexistent-pages"},
            )


if __name__ == "__main__":
    main()
