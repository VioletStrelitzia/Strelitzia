"""Build-only GPUI overrides. Keep the workspace lock and registry cache pristine."""
import hashlib
import json
import os
import subprocess
import tarfile
import tempfile
import tomllib
from pathlib import Path

import grammar_tables


def prepare():
    lock = Path('Cargo.lock').read_bytes()
    patch = b''.join(Path('tools', p).read_bytes()
                     for p in ('gpui.patch', 'first-frame.patch', 'surface.patch', 'glyph-variants.patch',
                               'xim.patch', 'interaction.patch'))
    extra = {
        'gpui/src/frame_trace.rs': Path('tools/frame_trace.rs').read_bytes(),
        'gpui_platform_linux/src/linux/x11/frame_input.rs': Path('tools/frame_input.rs').read_bytes(),
        'gpui/src/glyph_variants.rs': Path('tools/glyph_variants.rs').read_bytes(),
        'gpui_renderer_wgpu/src/glyph_masks.rs': Path('tools/glyph_masks.rs').read_bytes(),
        'gpui_renderer_wgpu/build.rs': Path('tools/vulkan_shaders.rs').read_bytes(),
        'gpui_platform_linux/src/linux/wayland/first_delivery.rs': Path('tools/first_delivery.rs').read_bytes(),
        'fontdb/src/font_catalog.rs': Path('tools/font_catalog.rs').read_bytes(),
        'cosmic-text/src/word_cache.rs': Path('tools/word_cache.rs').read_bytes(),
    }
    cache = Path('target/gpui').resolve()
    cache.mkdir(parents=True, exist_ok=True)
    key = hashlib.sha256(grammar_tables.KEY + lock + patch + b''.join(extra.values())
                         + Path(__file__).read_bytes() + bytes(cache)).hexdigest()[:20]
    root = cache / key
    config = root / 'config.toml'
    if config.is_file():
        return config

    home = Path(os.environ.get('CARGO_HOME', Path.home() / '.cargo'))
    archives = home / 'registry/cache'
    packages = tomllib.loads(lock.decode())['package']
    names = ('gpui_platform_linux', 'gpui_renderer_wgpu', 'cosmic-text', 'gpui', 'fontdb',
             'wgpu-hal', 'wgpu-core', 'zed-xim')
    with tempfile.TemporaryDirectory(dir=cache) as tmp:
        stage = Path(tmp)
        overrides = ['[env]', 'VIOLET_TEXT_LAYERS = "1"',
                     '[resolver]', f'lockfile-path = {json.dumps(str(root / "Cargo.lock"))}',
                     '[patch.crates-io]']
        for name in names + grammar_tables.NAMES:
            # GPUI's text system and the SVG loader use different fontdb versions.
            pkg, = (p for p in packages if p['name'] == name
                    and (name != 'fontdb' or p['version'] == '0.23.0'))
            folder = f"{name}-{pkg['version']}"
            archive = next((p for p in archives.glob(f'*/{folder}.crate')
                            if hashlib.sha256(p.read_bytes()).hexdigest() == pkg['checksum']), None)
            if not archive:
                raise SystemExit(f'Missing verified {folder}.crate; run cargo fetch --locked first')
            with tarfile.open(archive) as crate:
                crate.extractall(stage, filter='data')
            (stage / folder).rename(stage / name)
            overrides.append(f'{name}.path = {json.dumps(str(root / name))}')
            # Replace the source identity. Cargo --locked checks the entire graph.
            original = ''.join(f'{k} = "{pkg[k]}"\n' for k in ('name', 'version', 'source', 'checksum'))
            if lock.count(original.encode()) != 1:
                raise SystemExit(f'Unexpected Cargo.lock entry for {name}')
            lock = lock.replace(original.encode(), original.split('source = ')[0].encode())
        grammar_tables.apply(stage)
        # The shader build script uses the same pinned compiler as wgpu-hal.
        # No new registry packages are needed, even in offline mode.
        begin = lock.index(b'name = "gpui_renderer_wgpu"\n')
        end = lock.index(b'\n[[package]]', begin)
        pos = lock.index(b' "parking_lot",', begin, end)
        lock = lock[:pos] + b' "naga",\n' + lock[pos:]
        subprocess.run(['patch', '-p1', '--batch', '--fuzz=0', '--silent'], cwd=stage,
                       input=patch, stdout=2, check=True)
        for rel, payload in extra.items():
            with (stage / rel).open('xb') as f:
                f.write(payload)
        # Prioritize size in application glue, platform integration and
        # desktop IPC. Keep GPUI, its renderer, document processing and the
        # editor viewport at the normal release optimization level.
        for crate in ('violet-app', 'gpui_platform_linux', 'ashpd', 'zbus'):
            overrides += [f'[profile.release.package.{crate}]', 'opt-level = "s"',
                          'codegen-units = 8']
        for crate in ('violet-core', 'violet-document', 'violet-records', 'violet-workspace',
                      'violet-editor', 'ropey', 'memchr', 'simdutf8', 'regex-automata',
                      'unicode-segmentation', 'cosmic-text', 'gpui_renderer_wgpu'):
            overrides += [f'[profile.release.package.{crate}]', 'opt-level = 3']
        (stage / 'Cargo.lock').write_bytes(lock)
        (stage / 'config.toml').write_text('\n'.join(overrides) + '\n')
        try:
            stage.rename(root)
        except OSError:
            if not config.is_file():
                raise
    return config


if __name__ == '__main__':
    print(prepare())
