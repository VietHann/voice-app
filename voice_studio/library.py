"""Local-only SQLite voice library and synthesis history."""
import sqlite3
import shutil
import uuid
from pathlib import Path
from datetime import datetime, timezone

class Library:
    def __init__(self, root):
        self.root = Path(root)
        self.root.mkdir(parents=True, exist_ok=True)
        self.voices = self.root / "voices"
        self.voices.mkdir(exist_ok=True)
        self.db = sqlite3.connect(self.root / "library.sqlite3")
        self.db.row_factory = sqlite3.Row
        self.db.executescript("""
        CREATE TABLE IF NOT EXISTS voices(id TEXT PRIMARY KEY, name TEXT NOT NULL,
          path TEXT NOT NULL, transcript TEXT NOT NULL, consent INTEGER NOT NULL CHECK(consent=1));
        CREATE TABLE IF NOT EXISTS history(id TEXT PRIMARY KEY, text TEXT NOT NULL,
          voice TEXT NOT NULL, path TEXT NOT NULL, created TEXT NOT NULL);
        """)
    def add_voice(self, name, source, transcript="", consent=False):
        source = Path(source)
        if not consent:
            raise ValueError("Bạn cần có quyền sử dụng giọng nói.")
        if not name.strip() or not source.is_file() or source.suffix.lower() not in (".wav",".mp3",".flac",".m4a",".ogg"):
            raise ValueError("Tên hoặc file âm thanh không hợp lệ.")
        if not 0 < source.stat().st_size <= 25*1024*1024:
            raise ValueError("File âm thanh phải có dung lượng tối đa 25 MB.")
        ident = uuid.uuid4().hex
        dest = self.voices / (ident + source.suffix.lower())
        shutil.copyfile(source, dest)
        try:
            with self.db:
                self.db.execute("INSERT INTO voices VALUES (?,?,?,?,1)", (ident,name.strip(),str(dest),transcript.strip()))
        except Exception:
            dest.unlink(missing_ok=True)
            raise
        return ident
    def list_voices(self):
        return self.db.execute("SELECT * FROM voices ORDER BY name").fetchall()
    def get_voice(self, ident):
        return self.db.execute("SELECT * FROM voices WHERE id=?", (ident,)).fetchone()
    def delete_voice(self, ident):
        row = self.get_voice(ident)
        if row:
            Path(row["path"]).unlink(missing_ok=True)
            with self.db:
                self.db.execute("DELETE FROM voices WHERE id=?", (ident,))
    def add_history(self, text, voice, path):
        ident = uuid.uuid4().hex
        with self.db:
            self.db.execute("INSERT INTO history VALUES (?,?,?,?,?)", (ident,text,voice,str(path),datetime.now(timezone.utc).isoformat()))
        return ident
    def list_history(self):
        return self.db.execute("SELECT * FROM history ORDER BY created DESC").fetchall()
    def delete_history(self, ident):
        row = self.db.execute("SELECT path FROM history WHERE id=?", (ident,)).fetchone()
        if row:
            Path(row["path"]).unlink(missing_ok=True)
            with self.db:
                self.db.execute("DELETE FROM history WHERE id=?", (ident,))
