"""Offline fixture for the optional ZCode exporter."""
import importlib.util
import json
from pathlib import Path
import sqlite3
import tempfile
import unittest


spec = importlib.util.spec_from_file_location("zcode", Path(__file__).with_name("export-zcode.py"))
zcode = importlib.util.module_from_spec(spec)
spec.loader.exec_module(zcode)


class ExportTests(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        self.db = self.root / "copy #1.sqlite"
        self.dest = self.root / "out"
        db = sqlite3.connect(self.db)
        db.executescript("""
            CREATE TABLE session(id, time_deleted);
            CREATE TABLE message(id, session_id, time_created, sequence, data);
            CREATE TABLE part(id, session_id, message_id, sequence, time_created, data);
            INSERT INTO session VALUES(1, NULL), (2, 123), (3, NULL);
            INSERT INTO message VALUES(2,1,9,1,'{"role":"assistant"}'),
                (1,1,10,0,'{"role":"user","ignored":"private"}'),
                (3,2,11,0,'{"role":"user"}');
            INSERT INTO part VALUES(2,1,1,1,1,'{"type":"text","text":"乙"}'),
                (1,1,1,0,2,'{"type":"text","text":"甲"}'),
                (3,1,2,0,3,'{"type":"tool","callID":"x","state":{"input":{},"output":"ok"}}'),
                (4,2,1,0,4,'{"type":"text","text":"deleted"}');
        """)
        db.close()

    def test_order_scope_permissions_and_no_overwrite(self):
        original = self.db.read_bytes()
        self.assertEqual(zcode.export(self.db, self.dest), (1, 2))
        self.assertEqual(self.db.read_bytes(), original)
        (copy,) = self.dest.iterdir()
        self.assertEqual(self.dest.stat().st_mode & 0o777, 0o700)
        self.assertEqual(copy.stat().st_mode & 0o777, 0o600)
        data = copy.read_text()
        a, b = map(json.loads, data.splitlines())
        self.assertEqual([p['text'] for p in a['parts']], ['甲', '乙'])
        self.assertEqual(a['role'], 'user')
        self.assertEqual(b['parts'][0]['state']['output'], 'ok')
        self.assertNotIn('private', data)
        self.assertNotIn('deleted', data)
        with self.assertRaises(FileExistsError):
            zcode.export(self.db, self.dest)
        self.assertEqual(copy.read_text(), data)

    def test_reject_wal_and_clean_partial_output(self):
        wal = self.db.with_name(self.db.name + '-wal')
        wal.write_bytes(b'pending')
        with self.assertRaises(ValueError):
            zcode.export(self.db, self.dest)
        self.assertFalse(self.dest.exists())
        wal.unlink()
        db = sqlite3.connect(self.db)
        db.execute("UPDATE part SET data='not-json' WHERE id=3")
        db.commit()
        db.close()
        with self.assertRaises(ValueError):
            zcode.export(self.db, self.dest)
        self.assertFalse(self.dest.exists())


if __name__ == '__main__':
    unittest.main()
