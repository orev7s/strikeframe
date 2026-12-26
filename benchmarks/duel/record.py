"""Record a trusted artist's task commands. No shell, background logging or transcript access."""
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import time
from datetime import datetime, timezone

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
BLENDER = ['blender', '-b', '--factory-startup', '--disable-autoexec', '--python-exit-code', '1']
SOURCES = {'fx': 'shot.fx', 'blender': 'shot.py'}
COMMON = ('brief.md', 'methods.md', 'plate.png', 'jewel.glb', 'poses.png')
FINAL = {0, 12, 16, 19, 23, 28, 34, 39, 47}
LIMIT = 6144


def stamp():
    return datetime.now(timezone.utc).isoformat(timespec='microseconds'), time.monotonic_ns()


def digest(data):
    return hashlib.sha256(data).hexdigest()


def fixture_ids():
    return {p: digest((HERE / p).read_bytes()) for p in COMMON}


def portable(s):
    # Normalize the same text the artist receives. No unfiltered child logs in the ledger.
    s = s.replace(str(ROOT), '$ROOT').replace(str(Path.home()), '$HOME')
    s = re.sub(r"""(?:[$](?:ROOT|HOME)/[^\s"']*?)?[.]work/""", '$LOCAL/', s)
    s = re.sub(r'/(home|Users)/[^/\s"\']+', '$HOME', s)
    return re.sub(r'/tmp/[^/\s"\']+', '$TMP', s)


def bounded(s):
    raw = portable(s).encode()
    if len(raw) <= LIMIT:
        return raw.decode(), len(raw)
    note = f'\n[truncated, {len(raw)} bytes before cap]\n'
    return (raw[:4096].decode(errors='ignore') + note
            + raw[-(LIMIT - 4096 - len(note)):].decode(errors='ignore')), len(raw)


def source_edit(before, op, text):
    if op == 'put':
        return text
    pairs = json.loads(text)
    if not isinstance(pairs, list) or not pairs:
        raise ValueError('edit needs a JSON array of [old, new] pairs')
    for pair in pairs:
        if not isinstance(pair, list) or len(pair) != 2 or not all(isinstance(s, str) for s in pair):
            raise ValueError('expected [old, new] strings')
        old, new = pair
        if not old or before.count(old) != 1:
            raise ValueError(f'expected exactly one match for {old!r}')
        before = before.replace(old, new, 1)
    return before


def native(tool, args, threads=4):
    return (['fx'] if tool == 'fx' else [*BLENDER, '-t', str(threads)]) + args


def render_args(tool, dest, frames, threads=4):
    if tool == 'blender':
        return [native(tool, ['-P', SOURCES[tool], '--', dest, *map(str, frames)], threads)]
    if not frames:
        return [native(tool, ['sequence', SOURCES[tool], '-o', dest])]
    return [native(tool, ['frame', SOURCES[tool], '-a', f'{f}f', '-o', f'{dest}/{f:05}.png'])
            for f in frames]


def actual(argv):
    # Optional local adapters replace only the executable and its fixed startup flags.
    if argv[0] == 'fx':
        return [os.environ.get('DUEL_FX', 'fx'), *argv[1:]]
    launcher = os.environ.get('DUEL_BLENDER_LAUNCHER')
    if launcher:
        return [sys.executable, launcher, *argv[len(BLENDER):]]
    return argv


def make_sheet(path, frames, dest):
    from PIL import Image, ImageChops, ImageDraw, ImageFont

    bg = Image.open(HERE/'plate.png').convert('RGB')
    cols = min(3, len(frames))
    w, h = (720, 480) if len(frames) <= 2 else (480, 320)
    sheet = Image.new('RGB', (cols*w, ((len(frames)+cols-1)//cols)*(h+24)), '#10151d')
    draw = ImageDraw.Draw(sheet)
    visible = []
    for i, f in enumerate(frames):
        with Image.open(path/f'{f:05}.png') as im:
            if im.format != 'PNG' or im.size != bg.size:
                raise ValueError(f'bad PNG dimensions at {f}')
            if im.mode not in ('RGB', 'RGBA') or ('A' in im.mode and im.getextrema()[3] != (255, 255)):
                raise ValueError(f'expected opaque RGB at {f}')
            rgb = im.convert('RGB')
        if max(c[1] for c in ImageChops.difference(rgb, bg).getextrema()) >= 12:
            visible.append(f)
        x, y = (i % cols)*w, (i // cols)*(h+24)
        sheet.paste(rgb.resize((w, h), Image.Resampling.LANCZOS), (x, y))
        draw.text((x+8, y+h+3), f'Frame {f:02}', '#94e0dc', font=ImageFont.load_default(size=16))
    sheet.save(dest)
    return visible


def require(ok, message):
    if not ok:
        raise ValueError(message)


def entries(path):
    return [json.loads(line) for line in path.read_text(encoding='utf-8').splitlines()]


def run_event(row, history, folder, work):
    tool, op, *args = row['argv']
    text = row['stdin']
    src = work / SOURCES[tool]
    if op == 'start':
        require(not src.exists(), 'start in a clean entry directory')
        row['fixtures'] = fixture_ids()
        return (HERE/'brief.md').read_text(encoding='utf-8')
    before = src.read_bytes() if src.exists() else None
    require((digest(before) if before is not None else None) == history[-1]['source'],
            'source changed outside recorder')
    if op in ('put', 'edit'):
        new = source_edit((before or b'').decode(), op, text).encode()
        src.write_bytes(new)
        return f'{src.name} saved ({len(new)} bytes)\n'
    if op == 'read':
        content = src.read_text(encoding='utf-8').splitlines(keepends=True)
        return ''.join(content[int(args[0])-1 if args else 0:int(args[1]) if len(args)>1 else None])
    if op == 'seen':
        proof = next((e for e in history if e.get('proof') == args[0] and not e['status']), None)
        require(proof and proof['source'] == history[-1]['source'], 'need current proof name')
        row['seen'] = proof['proof']
        return f"review recorded for {row['seen']}\n"
    if op == 'finish':
        seen = {e['seen'] for e in history if e.get('seen')}
        reviews = [e for e in history if e.get('proof') in seen and not e['status'] and e['visible']]
        reviewed = {f for e in reviews if e['source'] == history[-1]['source'] for f in e['frames']}
        require(len(reviews) >= 2 and FINAL <= reviewed, 'review a first proof and final required frames')
        lines = text.strip().splitlines()
        require(len(lines) == 4 and all(re.match(r'^(10|[1-9])/10 .+', s) for s in lines),
                'need four N/10 reason lines in brief order')
        require(history[0]['fixtures'] == fixture_ids(), 'shared inputs changed')
        return 'source locked, four ratings recorded\n'
    if op == 'run':
        require(args, 'missing native query')
        if tool == 'fx':
            require(args[0] in ('spec', 'help', 'check', 'list', 'project', 'asset-info',
                                '--help', '--version'), 'use run for inspection only')
        else:
            require(args[0] in ('--help', '--version', '--python-expr'), 'use run for inspection only')
        commands = [native(tool, args)]
    elif op == 'render':
        name, *numbers = args
        require(re.fullmatch('[A-Za-z][A-Za-z0-9_-]{0,31}', name), 'invalid proof name')
        frames = list(map(int, numbers))
        require(len(frames) == len(set(frames)) and all(0 <= f <= 47 for f in frames),
                'use unique frame numbers in 0..47')
        out = folder/name
        out.mkdir()
        commands = render_args(tool, os.path.relpath(out, work), frames)
    else:
        raise ValueError('unknown command')
    for cmd in commands:
        row['commands'].append(cmd)
        result = subprocess.run(actual(cmd), cwd=work, stdin=subprocess.DEVNULL,
                                stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
        row['message'] += result.stdout.decode('utf-8', 'replace')
        if result.returncode:
            row['status'] = result.returncode
            return ''
    if op == 'render':
        sheet = folder/f'{name}.png'
        frames = frames or list(range(48))
        visible = make_sheet(out, frames, sheet)
        row.update(proof=name, frames=frames, visible=visible)
        return f'\nOpen {os.path.relpath(sheet, ROOT)} then record seen {name}\n'
    return ''


def main():
    when, begin = stamp()
    tool, op, *args = sys.argv[1:]
    work = HERE/tool
    src = work/SOURCES[tool]
    folder = ROOT/'target'/'duel'/'runs'/tool
    ledger = folder/'events.jsonl'
    if op == 'start':
        folder.mkdir(parents=True)
        work.mkdir(exist_ok=True)
    history = entries(ledger) if ledger.exists() else []
    require(history or op == 'start', 'call start first')
    require(not history or history[-1]['argv'][1] != 'finish' or history[-1]['status'], 'already finished')
    text = sys.stdin.buffer.read().decode() if op in ('put', 'edit', 'finish') else ''
    argv = sys.argv[1:]
    require(portable(text) == text and all(portable(s) == s for s in argv), 'use portable inputs')
    row = dict(argv=argv, stdin=text, start_utc=when, start_ns=begin, commands=[], status=0, message='')
    try:
        tail = run_event(row, history, folder, work)
    except Exception as error:
        row['status'] = 1
        tail = f'{type(error).__name__} {error}\n'
    row['output'], row['uncapped_bytes'] = bounded(row.pop('message') + tail)
    row['source'] = digest(src.read_bytes()) if src.exists() else None
    row['end_utc'], row['end_ns'] = stamp()
    row['previous'] = digest(ledger.read_bytes()) if ledger.exists() else None
    with ledger.open('a', encoding='utf-8') as file:
        file.write(json.dumps(row, ensure_ascii=False, separators=(',', ':'))+'\n')
    sys.stdout.buffer.write(row['output'].encode())
    return row['status']


if __name__ == '__main__':
    sys.exit(main())
