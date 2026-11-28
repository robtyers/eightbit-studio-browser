#!/usr/bin/env python3
"""Assemble or verify the independently authored BBC Model B firmware."""

import argparse
from decimal import Decimal, ROUND_HALF_UP, localcontext
import hashlib
import json
import os
from pathlib import Path
import select
import signal
import stat
import subprocess
import tempfile
import time


ROOT = Path(__file__).resolve().parent.parent
SOURCE = ROOT / 'families/acorn/firmware/original'
IMAGE = SOURCE / 'runtime.bbcrom'
RECEIPT = SOURCE / 'runtime-manifest.json'
BANK_SIZE = 0x4000
GLYPH_BYTES = 96 * 10
IMAGE_SIZE = 2 * BANK_SIZE + GLYPH_BYTES
OBJECTS = ('basic', 'mos', 'dfs')


def sha256(data):
    return hashlib.sha256(data).hexdigest()


def inputs():
    paths = [SOURCE / name for name in ('characters.txt', 'linker.cfg')]
    for name in OBJECTS:
        paths.append(SOURCE / f'{name}.s')
        paths.extend(SOURCE.glob(f'{name}*.inc'))
    result = {}
    for path in sorted(paths):
        if path.is_symlink() or not path.is_file():
            raise ValueError(f'Expected original firmware source file {path.name}')
        result[path.name] = path.read_bytes()
    return result


def glyphs(source):
    rows = bytearray()
    for line in source.decode('ascii').splitlines():
        if not line or line.startswith('#'):
            continue
        character, hex_rows = line.split()
        values = bytes.fromhex(hex_rows)
        if int(character, 16) != 0x20 + len(rows) // 10:
            raise ValueError('BBC glyphs must be listed in character order')
        if len(values) != 7 or any(value > 31 for value in values):
            raise ValueError(f'BBC glyph {character} must have seven five-bit rows')
        rows.extend(b'\0' + values + b'\0\0')
    if len(rows) != GLYPH_BYTES:
        raise ValueError('Expected all 96 BBC glyphs')
    return rows


def bitmap_glyphs(rows):
    result = bytearray()
    for offset in range(0, len(rows), 10):
        result.append(0)
        result.extend(value << 2 for value in rows[offset + 1:offset + 8])
    return result


def tone_periods():
    # The original table quantises documented BBC pitch numbers to the PSG divider.
    with localcontext() as context:
        context.prec = 48
        periods = []
        for pitch in range(256):
            frequency = Decimal(440) * Decimal(2) ** (Decimal(pitch - 88) / 48)
            period = (Decimal(125_000) / frequency).to_integral_value(rounding=ROUND_HALF_UP)
            periods.append(int(period))
    return bytes(value & 0xff for value in periods) + bytes(value >> 8 for value in periods)


def manifest(sources, image):
    if len(image) != IMAGE_SIZE:
        raise ValueError('Unexpected BBC firmware size')
    if image[2 * BANK_SIZE - 0x400:2 * BANK_SIZE - 0x100] != b'\xff' * 0x300:
        raise ValueError('BBC MOS overlays the I/O window')
    for offset in (-6, -4, -2):
        vector = int.from_bytes(image[2 * BANK_SIZE + offset:2 * BANK_SIZE + offset + 2], 'little')
        if not 0xC000 <= vector < 0xFC00:
            raise ValueError('BBC hardware vector points outside MOS code')
    debug = image[BANK_SIZE - 16:BANK_SIZE]
    dispatch = int.from_bytes(debug[6:8], 'little')
    prompt = int.from_bytes(debug[8:10], 'little')
    if (debug[:6] != b'BBCD\x01\x00' or debug[10:] != bytes((0x60, 0x62, 0x64, 0x85, 0, 0))
            or not 0x8000 <= prompt < dispatch < 0xBFF0
            or image[dispatch - 0x8000:dispatch - 0x8000 + 2] != b'\x24\xff'
            or image[prompt - 0x8000:prompt - 0x8000 + 2] != b'\xa6\x84'):
        raise ValueError('BBC BASIC debug descriptor does not match the guest entry points')
    if image[-GLYPH_BYTES:] != glyphs(sources['characters.txt']):
        raise ValueError('BBC glyph data does not match the original character source')
    return {
        'schemaVersion': 1,
        'profile': 'eightbit-bbc-model-b-original-2',
        'imageBytes': len(image),
        'imageSha256': sha256(image),
        'basicSha256': sha256(image[:BANK_SIZE]),
        'mosSha256': sha256(image[BANK_SIZE:2 * BANK_SIZE]),
        'glyphsSha256': sha256(image[-GLYPH_BYTES:]),
        'builderSha256': sha256(Path(__file__).read_bytes()),
        'sourceSha256': {name: sha256(data) for name, data in sources.items()},
    }


def run(tool, args, work):
    if os.name != 'posix':
        raise ValueError('Rebuild original BBC firmware on macOS or Linux')
    deadline = time.monotonic() + 30
    with subprocess.Popen(
        [str(tool), *args], cwd=work, env={'PATH': os.defpath, 'LC_ALL': 'C'},
        stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
        start_new_session=True,
    ) as process:
        try:
            ready, _, _ = select.select([process.stdout], [], [], max(0, deadline - time.monotonic()))
            if not ready:
                raise ValueError(f'{tool.name} timed out')
            output = os.read(process.stdout.fileno(), 4096)
            if output:
                raise ValueError(output.decode('utf-8', errors='replace'))
            status = process.wait(timeout=max(0, deadline - time.monotonic()))
            if status:
                raise ValueError(f'{tool.name} exited with status {status}')
        finally:
            if process.returncode is None:
                try:
                    os.killpg(process.pid, signal.SIGKILL)
                except ProcessLookupError:
                    pass
                process.wait(timeout=5)


def assemble(sources, ca65, ld65):
    rows = glyphs(sources['characters.txt'])
    with tempfile.TemporaryDirectory(prefix='eightbit-bbc-build-') as directory:
        work = Path(directory)
        for name, data in sources.items():
            (work / name).write_bytes(data)
        (work / 'bitmap-glyphs.bin').write_bytes(bitmap_glyphs(rows))
        (work / 'tone-periods.bin').write_bytes(tone_periods())
        for name in OBJECTS:
            run(ca65, ['-o', name + '.o', name + '.s'], work)
        run(ld65, ['-C', 'linker.cfg', '-o', 'banks', *(name + '.o' for name in OBJECTS)], work)
        flags = os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK
        with os.fdopen(os.open(work / 'banks', flags), 'rb') as output:
            info = os.fstat(output.fileno())
            if not stat.S_ISREG(info.st_mode) or info.st_size != 2 * BANK_SIZE:
                raise ValueError('Expected a regular file with two stock-size BBC ROM windows')
            image = output.read(2 * BANK_SIZE + 1)
    if len(image) != 2 * BANK_SIZE:
        raise ValueError('Expected two stock-size BBC ROM windows')
    return image + rows


def verify(sources, image):
    for path, limit in ((IMAGE, IMAGE_SIZE), (RECEIPT, 8192)):
        if path.is_symlink() or not path.is_file() or path.stat().st_size > limit:
            raise ValueError(f'Expected a regular original firmware file at {path.name}')
    expected = manifest(sources, image)
    if json.loads(RECEIPT.read_bytes()) != expected or IMAGE.read_bytes() != image:
        raise ValueError('BBC firmware image or original source does not match its receipt')
    return expected


def publish(image, receipt):
    outputs = ((IMAGE, image), (RECEIPT, (json.dumps(receipt, indent=2) + '\n').encode()))
    for path, _ in outputs:
        if path.is_symlink() or (path.exists() and not path.is_file()):
            raise ValueError(f'Refusing to replace a non-regular file at {path.name}')
    with tempfile.TemporaryDirectory(prefix='.bbc-build-', dir=SOURCE) as directory:
        staging = Path(directory)
        for path, data in outputs:
            (staging / path.name).write_bytes(data)
        # Each output is atomic. Verification rejects an interrupted publication
        # if the image and its receipt come from different invocations.
        for path, _ in outputs:
            (staging / path.name).replace(path)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument('--verify', action='store_true', help='Verify the checked-in image and sources')
    mode.add_argument('--check', action='store_true', help='Rebuild and compare with the checked-in image')
    mode.add_argument('--publish', action='store_true', help='Replace the repository-owned image and receipt')
    mode.add_argument('--output', type=Path, help='Write a scratch image to a new file')
    parser.add_argument('--ca65', type=Path)
    parser.add_argument('--ld65', type=Path)
    parser.add_argument('--json', action='store_true', help='Print the verified receipt')
    args = parser.parse_args()
    try:
        sources = inputs()
        if args.verify:
            if IMAGE.is_symlink() or not IMAGE.is_file() or IMAGE.stat().st_size != IMAGE_SIZE:
                raise ValueError('Expected the fixed-size original BBC firmware image')
            result = verify(sources, IMAGE.read_bytes())
        else:
            for tool in (args.ca65, args.ld65):
                if not tool or not tool.is_absolute() or not tool.is_file() or not os.access(tool, os.X_OK):
                    raise ValueError('Select absolute paths to separately installed ca65 and ld65')
            image = assemble(sources, args.ca65, args.ld65)
            result = manifest(sources, image)
            if args.check:
                verify(sources, image)
            elif args.publish:
                publish(image, result)
            else:
                with args.output.open('xb') as output:
                    output.write(image)
        print(json.dumps(result) if args.json else result['imageSha256'])
    except (OSError, ValueError, subprocess.SubprocessError) as error:
        parser.error(str(error))


if __name__ == '__main__':
    main()
