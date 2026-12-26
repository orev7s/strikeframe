"""Verify an artist's event chain and reconstruct source and observable token counts."""
import argparse
from datetime import datetime
import hashlib
import json
from pathlib import Path
import shlex

import tiktoken

from record import (FINAL, HERE, LIMIT, SOURCES, digest, fixture_ids, native,
                    render_args, require, source_edit)


def audit(ledger, expected=None):
    enc = tiktoken.get_encoding('o200k_base')

    def tokens(text):
        return len(enc.encode_ordinary(text))

    data = ledger.read_bytes()
    chain = hashlib.sha256()
    events = []
    source = None
    first = None
    proofs = {}
    reviews = []
    for i, line in enumerate(data.splitlines(keepends=True), 1):
        e = json.loads(line)
        tool, op, *args = e['argv']
        require(e['previous'] == (chain.hexdigest() if i > 1 else None), f'chain break at {i}')
        chain.update(line)
        if i == 1:
            require(op == 'start' and not e['status'], 'missing start')
            require(e['fixtures'] == fixture_ids(), 'shared fixture hashes differ')
            require(e['output'].encode() == (HERE/'brief.md').read_bytes(), 'brief differs')
            artist, origin = tool, e['start_ns']
        require(tool == artist and e['start_ns'] <= e['end_ns'], f'invalid event {i}')
        require(not events or e['start_ns'] >= events[-1]['end_ns'], f'overlap at {i}')
        require(len(e['output'].encode()) <= LIMIT, f'output cap at {i}')
        for key in ['start_utc', 'end_utc']:
            require(datetime.fromisoformat(e[key]).utcoffset().total_seconds() == 0, 'expected UTC')
        if not e['status'] and op in ('put', 'edit'):
            source = source_edit(source or '', op, e['stdin'])
        require((digest(source.encode()) if source is not None else None) == e['source'],
                f'source mismatch at {i}')
        if op == 'run' and e['commands']:
            require(e['commands'] == [native(tool, args)], f'query changed at {i}')
        if op == 'render' and e['commands']:
            dest = f'../../../target/duel/runs/{tool}/{args[0]}'
            requested = list(map(int, args[1:]))
            cmds = render_args(tool, dest, requested)
            require(cmds[:len(e['commands'])] == e['commands'], f'command changed at {i}')
            if not e['status']:
                require(cmds == e['commands'] and e['frames'] == (requested or list(range(48))),
                        f'incomplete proof at {i}')
                require(e['proof'] == args[0] and set(e['visible']) <= set(e['frames']), 'bad proof')
                proofs[args[0]] = e
                if first is None and e['visible']:
                    first = e
        if op == 'seen' and not e['status']:
            proof = proofs[args[0]]
            require(proof['source'] == e['source'] and e['seen'] == args[0], 'stale review')
            if proof['visible']:
                reviews.append(e)
        e.update(index=i, input_tokens=tokens(shlex.join(e['argv'])+'\n'+e['stdin']),
                 output_tokens=tokens(e['output']))
        events.append(e)
    require(first and reviews and source, 'missing proof, review or source')
    last = events[-1]
    require(last['argv'][1] == 'finish' and not last['status'], 'unfinished recording')
    final_proofs = {e['seen'] for e in reviews if e['source'] == last['source']}
    require(len({e['seen'] for e in reviews}) >= 2 and
            FINAL <= {f for name in final_proofs for f in proofs[name]['frames']}, 'incomplete review')
    expected = expected or HERE/artist/SOURCES[artist]
    require(source.encode() == expected.read_bytes(), 'final source differs from recorded edits')

    def counts(rows):
        inputs = sum(e['input_tokens'] for e in rows)
        outputs = sum(e['output_tokens'] for e in rows)
        return dict(calls=len(rows), native_processes=sum(len(e['commands']) for e in rows),
                    errors=sum(bool(e['status']) for e in rows),
                    capped=sum(e['uncapped_bytes'] > LIMIT for e in rows),
                    input_tokens=inputs, output_tokens=outputs, combined_tokens=inputs+outputs)

    def mark(e):
        return dict(event=e['index'], utc=e['end_utc'], elapsed_s=(e['end_ns']-origin)/1e9)

    n = first['index']
    ratings = dict(zip(('discovery', 'authoring', 'iteration', 'overall'),
                       last['stdin'].strip().splitlines(), strict=True))
    return dict(artist=artist, ledger_sha256=chain.hexdigest(), source_sha256=last['source'],
                encoding=enc.name, tiktoken=tiktoken.__version__, final_source_tokens=tokens(source),
                start_utc=events[0]['start_utc'], first_visible=mark(first),
                first_review=mark(reviews[0]), final_review=mark(reviews[-1]), complete=mark(last),
                through_first_visible=counts(events[:n]), after_first_visible=counts(events[n:]),
                total=counts(events), ratings=ratings,
                calls=[dict(index=e['index'], op=e['argv'][1], status=e['status'],
                            input_tokens=e['input_tokens'], output_tokens=e['output_tokens'])
                       for e in events])


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('ledger', type=Path)
    parser.add_argument('--source', type=Path, help='override the artist source file to verify')
    args = parser.parse_args()
    print(json.dumps(audit(args.ledger, args.source), indent=2, ensure_ascii=False))
