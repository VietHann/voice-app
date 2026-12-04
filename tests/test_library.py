import tempfile
import unittest
from pathlib import Path
from voice_studio.library import Library

class LibraryTests(unittest.TestCase):
    def test_permission_and_persistence(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            sample = root / "sample.wav"
            sample.write_bytes(b"test")
            lib = Library(root / "data")
            with self.assertRaises(ValueError):
                lib.add_voice("Voice", sample)
            ident = lib.add_voice("Voice",sample,consent=True)
            self.assertTrue(Path(lib.get_voice(ident)["path"]).exists())
            lib.delete_voice(ident)
            self.assertEqual(len(lib.list_voices()),0)
            lib.db.close()
    def test_history_delete(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            sample = root / "output.wav"
            sample.write_bytes(b"test")
            lib = Library(root / "data")
            ident = lib.add_history("hello","auto",sample)
            self.assertEqual(len(lib.list_history()),1)
            lib.delete_history(ident)
            self.assertFalse(sample.exists())
            lib.db.close()
