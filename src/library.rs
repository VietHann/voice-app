use anyhow::{bail, Result};
use rusqlite::{params, Connection, OptionalExtension};
use std::{fs, path::{Path, PathBuf}};
use uuid::Uuid;
use crate::cloud::{audio_suffix, path_str};

#[derive(Clone, Debug)]
pub struct Voice { pub id: String, pub name: String, pub path: PathBuf, pub transcript: String }
#[derive(Clone, Debug)]
pub struct History { pub id: String, pub text: String, pub voice: String, pub path: PathBuf }

pub struct Library { db: Connection, root: PathBuf }
impl Library {
    pub fn open(root: &Path) -> Result<Self> {
        fs::create_dir_all(root.join("voices"))?;
        let db = Connection::open(root.join("library.sqlite3"))?;
        db.execute_batch("CREATE TABLE IF NOT EXISTS voices(id TEXT PRIMARY KEY,name TEXT NOT NULL,path TEXT NOT NULL,transcript TEXT NOT NULL,consent INTEGER NOT NULL CHECK(consent=1));
            CREATE TABLE IF NOT EXISTS history(id TEXT PRIMARY KEY,text TEXT NOT NULL,voice TEXT NOT NULL,path TEXT NOT NULL,created TEXT NOT NULL);
            CREATE TABLE IF NOT EXISTS preset_rights(id TEXT PRIMARY KEY, source TEXT NOT NULL, permission TEXT NOT NULL, recorded_at TEXT NOT NULL);")?;
        Ok(Self {db,root:root.into()})
    }
    pub fn voices(&self) -> Result<Vec<Voice>> {
        let mut stmt = self.db.prepare("SELECT id,name,path,transcript FROM voices WHERE consent=1 ORDER BY name")?;
        let rows = stmt.query_map([], |r| Ok(Voice{id:r.get(0)?,name:r.get(1)?,path:PathBuf::from(r.get::<_,String>(2)?),transcript:r.get(3)?}))?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }
    pub fn add_voice(&self, name:&str, source:&Path, transcript:&str, consent:bool) -> Result<()> {
        if !consent || name.trim().is_empty() { bail!("Name and explicit voice permission required"); }
        let suffix=audio_suffix(source)?;
        crate::reference::validate_reference(source)?;
        let id=Uuid::new_v4().simple().to_string();
        let path=self.root.join("voices").join(format!("{id}{suffix}"));
        fs::copy(source,&path)?;
        if let Err(e)=self.db.execute("INSERT INTO voices VALUES(?,?,?,?,1)",params![id,name.trim(),path_str(&path)?,transcript.trim()]) {
            let _=fs::remove_file(path); return Err(e.into());
        }
        Ok(())
    }
    pub fn add_preset(&mut self, slot:u8, source:&Path, transcript:&str, provenance:&str, permission:&str, consent:bool)->Result<()>{
        if !(1..=8).contains(&slot)||!consent||provenance.trim().is_empty()||permission.trim().is_empty(){bail!("Preset requires a valid slot, provenance and explicit permission");}
        let suffix=audio_suffix(source)?;
        crate::reference::validate_reference(source)?;
        let id=format!("voice_{slot}");
        let occupied:bool=self.db.query_row("SELECT EXISTS(SELECT 1 FROM voices WHERE id=?)",[&id],|r|r.get(0))?;
        if occupied{bail!("Preset already exists; remove it before replacing");}
        let path=self.root.join("voices").join(format!("{id}{suffix}"));
        if path.exists(){bail!("Preset destination already exists; inspect data directory");}
        fs::copy(source,&path)?;
        let result=(||->Result<()>{
            let tx=self.db.transaction()?;
            tx.execute("INSERT INTO voices VALUES(?,?,?,?,1)",params![id,id,path_str(&path)?,transcript.trim()])?;
            tx.execute("INSERT INTO preset_rights VALUES(?,?,?,strftime('%Y-%m-%dT%H:%M:%fZ','now'))",params![id,provenance.trim(),permission.trim()])?;
            tx.commit()?;Ok(())
        })();
        if result.is_err(){let _=fs::remove_file(&path);}
        result
    }
    pub fn preset_rights(&self,id:&str)->Result<Option<(String,String)>>{
        Ok(self.db.query_row("SELECT source,permission FROM preset_rights WHERE id=?",[id],|r|Ok((r.get(0)?,r.get(1)?))).optional()?)
    }
    fn delete(&self, table:&str, id:&str) -> Result<()> {
        let (query,delete,folder)=match table {
            "voices"=>("SELECT path FROM voices WHERE id=?","DELETE FROM voices WHERE id=?","voices"),
            "history"=>("SELECT path FROM history WHERE id=?","DELETE FROM history WHERE id=?","outputs"),
            _=>bail!("Invalid table"),
        };
        if let Some(path)=self.db.query_row(query,[id],|r|r.get::<_,String>(0)).optional()? {
            let p=PathBuf::from(path);
            let parent=self.root.join(folder);
            if p.parent()!=Some(parent.as_path()) { bail!("Refusing to delete outside managed storage"); }
            if p.exists() { fs::remove_file(p)?; }
            self.db.execute(delete,[id])?;
            if table=="voices"{self.db.execute("DELETE FROM preset_rights WHERE id=?",[id])?;}
        }
        Ok(())
    }
    pub fn rename_voice(&self,id:&str,name:&str)->Result<()> {
        if self.preset_rights(id)?.is_some(){bail!("Numbered preset names are fixed");}
        if name.trim().is_empty()||name.chars().count()>100{bail!("Voice name must contain 1–100 characters");}
        self.db.execute("UPDATE voices SET name=? WHERE id=?",params![name.trim(),id])?;
        Ok(())
    }
    pub fn delete_voice(&self,id:&str)->Result<()> {self.delete("voices",id)}
    pub fn delete_history(&self,id:&str)->Result<()> {self.delete("history",id)}
    pub fn add_history(&self,text:&str,voice:&str,path:&Path)->Result<()> {
        self.db.execute("INSERT INTO history VALUES(?,?,?,?,strftime('%Y-%m-%dT%H:%M:%fZ','now'))",params![Uuid::new_v4().to_string(),text,voice,path_str(path)?])?;
        Ok(())
    }
    pub fn history(&self)->Result<Vec<History>> {
        let mut stmt=self.db.prepare("SELECT id,text,voice,path FROM history ORDER BY created DESC")?;
        let rows=stmt.query_map([],|r|Ok(History{id:r.get(0)?,text:r.get(1)?,voice:r.get(2)?,path:PathBuf::from(r.get::<_,String>(3)?)}))?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn numbered_slots_require_rights_and_keep_names() {
        let t=tempfile::tempdir().unwrap();let source=t.path().join("test.wav");
        let mut w=hound::WavWriter::create(&source,hound::WavSpec{channels:1,sample_rate:8000,bits_per_sample:16,sample_format:hound::SampleFormat::Int}).unwrap();
        for i in 0..8000{w.write_sample(if i%2==0{1000i16}else{-1000i16}).unwrap();}w.finalize().unwrap();
        let mut lib=Library::open(t.path()).unwrap();
        assert!(lib.add_preset(1,&source,"","","",true).is_err());
        lib.add_preset(1,&source,"","Own recording","Own voice",true).unwrap();
        let v=lib.voices().unwrap().remove(0);assert_eq!(v.id,"voice_1");assert_eq!(v.name,"voice_1");assert!(v.path.ends_with("voice_1.wav"));
        assert!(lib.rename_voice(&v.id,"other").is_err());assert!(lib.preset_rights(&v.id).unwrap().is_some());
        assert!(lib.add_preset(1,&source,"","Own recording","Own voice",true).is_err());
        lib.delete_voice(&v.id).unwrap();assert!(lib.preset_rights(&v.id).unwrap().is_none());
    }
    #[test] fn library_checks_consent_and_persists() {
        let t=tempfile::tempdir().unwrap();
        let source=t.path().join("test.wav");
        let mut w=hound::WavWriter::create(&source,hound::WavSpec{channels:1,sample_rate:8000,bits_per_sample:16,sample_format:hound::SampleFormat::Int}).unwrap();
        for i in 0..8000{w.write_sample(if i%2==0{1000i16}else{-1000i16}).unwrap();}w.finalize().unwrap();
        let lib=Library::open(t.path()).unwrap();
        assert!(lib.add_voice("A",&source,"",false).is_err());
        lib.add_voice("A",&source,"",true).unwrap();
        let voice=lib.voices().unwrap().remove(0);
        assert!(voice.path.exists());
        lib.delete_voice(&voice.id).unwrap();
        assert!(lib.voices().unwrap().is_empty());
    }
}
