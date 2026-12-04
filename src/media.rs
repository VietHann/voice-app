use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::{fs, path::Path, process::{Command, Stdio}};
use wait_timeout::ChildExt;
use std::time::Duration;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings { pub speed:f32, pub steps:u32, pub volume:f32, pub selected:String, pub reduce_motion:bool, pub local_python:String }
impl Default for Settings {fn default()->Self{Self{speed:1.0,steps:32,volume:0.8,selected:"auto".into(),reduce_motion:false,local_python:if cfg!(windows){"python".into()}else{"python3".into()}}}}
impl Settings {
    pub fn load(path:&Path)->Self{
        let mut s:Self=fs::read(path).ok().and_then(|b|serde_json::from_slice(&b).ok()).unwrap_or_default();
        if !s.speed.is_finite()||!(0.5..=2.0).contains(&s.speed){s.speed=1.0;}
        if ![16,32,48].contains(&s.steps){s.steps=32;}
        if !s.volume.is_finite()||!(0.0..=1.0).contains(&s.volume){s.volume=0.8;}
        s
    }
    pub fn save(&self,path:&Path)->Result<()>{
        let parent=path.parent().context("Settings directory missing")?;
        let tmp=tempfile::NamedTempFile::new_in(parent)?;
        serde_json::to_writer(tmp.as_file(),self)?;
        tmp.as_file().sync_all()?;
        tmp.persist(path)?;
        Ok(())
    }
}
pub fn import_text(path:&Path)->Result<String>{
    if fs::metadata(path)?.len()>2*1024*1024{bail!("Text file is too large");}
    let raw=fs::read_to_string(path)?;
    let raw=raw.trim_start_matches('\u{feff}').replace("\r\n","\n");
    let text=if path.extension().and_then(|e|e.to_str()).is_some_and(|e|e.eq_ignore_ascii_case("srt")){
        raw.split("\n\n").filter_map(|block|{
            let mut lines=block.lines().map(str::trim);
            let first=lines.next()?;
            let timing=if first.chars().all(|c|c.is_ascii_digit()){lines.next()?}else{first};
            if !timing.contains("-->"){return None}
            let value=lines.filter(|l|!l.is_empty()).collect::<Vec<_>>().join(" ");
            (!value.is_empty()).then_some(value)
        }).collect::<Vec<_>>().join("\n\n")
    }else{raw};
    if text.trim().is_empty()||text.chars().count()>12000{bail!("Text must contain 1–12000 characters");}
    Ok(text)
}
pub fn export_mp3(source:&Path,target:&Path)->Result<()>{
    let dir=target.parent().context("Missing destination directory")?;
    let temp=tempfile::Builder::new().suffix(".mp3").tempfile_in(dir)?;
    let mut child=Command::new("ffmpeg").args(["-nostdin","-v","error","-y","-i"]).arg(source)
        .args(["-vn","-codec:a","libmp3lame","-q:a","2"]).arg(temp.path())
        .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().context("Install FFmpeg with libmp3lame")?;
    let status=match child.wait_timeout(Duration::from_secs(180))?{Some(s)=>s,None=>{let _=child.kill();let _=child.wait();bail!("MP3 export timed out")}};
    if !status.success()||temp.as_file().metadata()?.len()==0{bail!("MP3 conversion failed");}
    temp.persist(target)?;
    Ok(())
}
pub fn merge_wav(sources:&[std::path::PathBuf],target:&Path,gap_ms:u32)->Result<()>{
    if sources.len()<2||sources.len()>100||gap_ms>5000{bail!("Select 2–100 WAV files and a valid gap");}
    let first=hound::WavReader::open(&sources[0])?.spec();
    if first.channels==0||first.sample_rate==0||first.sample_format!=hound::SampleFormat::Int||first.bits_per_sample!=16{bail!("Expected PCM16 WAV");}
    let mut total=0u64;
    for p in sources{
        let r=hound::WavReader::open(p)?;
        if r.spec()!=first{bail!("WAV formats differ; regenerate with the same engine sample rate");}
        total=total.checked_add(r.len() as u64).context("WAV size overflow")?;
    }
    let gap=first.sample_rate as u64*gap_ms as u64/1000*first.channels as u64;
    total=total.checked_add(gap*(sources.len() as u64-1)).context("WAV size overflow")?;
    if total>1_000_000_000{bail!("Merged WAV exceeds size limit");}
    let mut tmp=tempfile::NamedTempFile::new_in(target.parent().context("Missing output directory")?)?;
    {
        let mut writer=hound::WavWriter::new(std::io::BufWriter::new(tmp.as_file_mut()),first)?;
        for (i,p) in sources.iter().enumerate(){
            if i>0{for _ in 0..gap{writer.write_sample(0i16)?;}}
            let mut reader=hound::WavReader::open(p)?;
            for sample in reader.samples::<i16>(){writer.write_sample(sample?)?;}
        }
        writer.finalize()?;
    }
    tmp.as_file().sync_all()?;
    tmp.persist_noclobber(target)?;
    Ok(())
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn srt_strips_cues(){let d=tempfile::tempdir().unwrap();let p=d.path().join("a.srt");fs::write(&p,"1\r\n00:00:00,000 --> 00:00:02,000\r\nXin chào\r\n\r\n2\r\n00:00:02,000 --> 00:00:04,000\r\nTạm biệt").unwrap();assert_eq!(import_text(&p).unwrap(),"Xin chào\n\nTạm biệt");}
    #[test]fn merge_keeps_order_and_gap(){
        let d=tempfile::tempdir().unwrap();
        let spec=hound::WavSpec{channels:1,sample_rate:8000,bits_per_sample:16,sample_format:hound::SampleFormat::Int};
        let mut paths=vec![];
        for i in 1..=2i16{let p=d.path().join(format!("{i}.wav"));let mut w=hound::WavWriter::create(&p,spec).unwrap();w.write_sample(i).unwrap();w.finalize().unwrap();paths.push(p);}
        let out=d.path().join("merged.wav");merge_wav(&paths,&out,1).unwrap();
        let samples=hound::WavReader::open(out).unwrap().samples::<i16>().collect::<hound::Result<Vec<_>>>().unwrap();
        assert_eq!(samples,vec![1,0,0,0,0,0,0,0,0,2]);
    }
    #[test]fn settings_roundtrip(){let d=tempfile::tempdir().unwrap();let p=d.path().join("settings.json");let s=Settings{speed:1.3,..Default::default()};s.save(&p).unwrap();assert_eq!(Settings::load(&p).speed,1.3);}
}
