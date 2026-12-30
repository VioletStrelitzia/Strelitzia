"""Make editable JSONL projections from a closed copy of a ZCode session DB.

No state, request headers, paths, session names, or model configuration from
other tables are included. Messages and tool payloads can still be sensitive.
"""
import argparse
import json
import os
from pathlib import Path
import sqlite3
import sys
from contextlib import closing


def project(db, session):
    messages = db.execute(
        'SELECT id, time_created, data FROM message WHERE session_id = ? '
        'ORDER BY sequence, time_created, id', (session,))
    for message, created, data in messages:
        meta = json.loads(data)
        parts = db.execute(
            'SELECT data FROM part WHERE session_id = ? AND message_id = ? '
            'ORDER BY sequence, time_created, id', (session, message))
        yield {
            'type': 'zcode_message',
            'role': meta['role'],
            'time_created': created,
            'parts': [json.loads(row[0]) for row in parts],
        }


def snapshot(path):
    if not path.is_file():
        raise ValueError('Expected a regular SQLite snapshot')
    for suffix in ('-wal', '-journal'):
        sidecar = path.with_name(path.name + suffix)
        if sidecar.exists() and sidecar.stat().st_size:
            raise ValueError('Use a closed snapshot with the journal checkpointed')
    stat = path.stat()
    return stat.st_dev, stat.st_ino, stat.st_size, stat.st_mtime_ns, stat.st_ctime_ns


def export(source, dest):
    path = source.resolve(strict=True)
    before = snapshot(path)
    with closing(sqlite3.connect(path.as_uri() + '?mode=ro&immutable=1', uri=True)) as db:
        db.execute('PRAGMA trusted_schema=OFF')
        db.execute('PRAGMA query_only=ON')
        rows = db.execute(
            'SELECT s.id FROM session s JOIN message m ON m.session_id = s.id '
            'WHERE s.time_deleted IS NULL GROUP BY s.id '
            'ORDER BY COUNT(*) DESC, s.id').fetchall()
        if not rows:
            raise ValueError('No active sessions with messages')
        dest.mkdir(mode=0o700, exist_ok=False)
        created = []
        messages = 0
        try:
            for i, (session,) in enumerate(rows, 1):
                file = dest / f'session-{i:04}.jsonl'
                fd = os.open(file, os.O_WRONLY | os.O_EXCL | os.O_CREAT, 0o600)
                created.append(file)
                with os.fdopen(fd, 'w', encoding='utf-8') as out:
                    for message in project(db, session):
                        out.write(json.dumps(message, ensure_ascii=False, allow_nan=False,
                                             separators=(',', ':')) + '\n')
                        messages += 1
            if before != snapshot(path):
                raise ValueError('Source changed during export')
        except BaseException:
            for file in created:
                file.unlink(missing_ok=True)
            dest.rmdir()
            raise
    return len(rows), messages


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('snapshot', type=Path, help='closed SQLite copy')
    parser.add_argument('output', type=Path, help='new private directory')
    args = parser.parse_args()
    try:
        sessions, messages = export(args.snapshot, args.output)
    except FileExistsError:
        sys.exit('Choose a new output directory.')
    except (sqlite3.Error, OSError, ValueError, TypeError, KeyError):
        sys.exit('Cannot export. Check the closed snapshot, ZCode schema and output directory.')
    print(f'Exported {sessions} sessions and {messages} messages.')


if __name__ == '__main__':
    main()
