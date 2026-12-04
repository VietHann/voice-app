use anyhow::Result;
use rodio::{Decoder, OutputStream, Sink};
use std::{fs::File, io::BufReader, path::Path, time::Duration};

pub struct Preview{sink:Option<Sink>,stream:Option<OutputStream>}
impl Preview{
    pub fn new()->Self{Self{sink:None,stream:None}}
    pub fn play(&mut self,path:&Path,volume:f32)->Result<()>{
        self.stop();
        let decoder=Decoder::new(BufReader::new(File::open(path)?))?;
        let (stream,handle)=OutputStream::try_default()?;
        let sink=Sink::try_new(&handle)?;sink.set_volume(volume.clamp(0.0,1.0));sink.append(decoder);
        self.sink=Some(sink);self.stream=Some(stream);Ok(())
    }
    pub fn stop(&mut self){if let Some(s)=self.sink.take(){s.stop();}self.stream=None;}
}
pub struct Player { sink: Option<Sink>, stream: Option<OutputStream>, pub peaks: Vec<f32>, pub duration: f32 }
impl Player {
    pub fn new()->Self {Self{sink:None,stream:None,peaks:Vec::new(),duration:0.0}}
    pub fn load(&mut self,path:&Path)->Result<()> {
        self.stop();
        let mut wav=hound::WavReader::open(path)?;
        let spec=wav.spec();
        let count=wav.len().max(1) as usize;
        self.duration=wav.duration() as f32/spec.sample_rate as f32;
        self.peaks=vec![0.0;180];
        for (i,s) in wav.samples::<i16>().enumerate() {
            let value=s? as f32 / 32768.0;
            let idx=(i*180/count).min(179);
            self.peaks[idx]=self.peaks[idx].max(value.abs());
        }
        let (stream,handle)=OutputStream::try_default()?;
        let sink=Sink::try_new(&handle)?;
        sink.pause();
        sink.append(Decoder::new(BufReader::new(File::open(path)?))?);
        self.sink=Some(sink); self.stream=Some(stream);
        Ok(())
    }
    pub fn pause(&self){if let Some(s)=&self.sink{s.pause();}}
    pub fn toggle(&self) { if let Some(s)=&self.sink { if s.is_paused(){s.play()}else{s.pause()} } }
    pub fn ended(&self)->bool {self.sink.as_ref().map_or(true,|s|s.empty())}
    pub fn seek(&self,sec:f32) {if let Some(s)=&self.sink {let _=s.try_seek(Duration::from_secs_f32(sec.max(0.0)));}}
    pub fn position(&self)->f32 {self.sink.as_ref().map_or(0.0,|s|s.get_pos().as_secs_f32())}
    pub fn active(&self)->bool {self.sink.as_ref().is_some_and(|s|!s.is_paused()&&!s.empty())}
    pub fn set_volume(&self,v:f32) {if let Some(s)=&self.sink{s.set_volume(v.clamp(0.0,1.0));}}
    pub fn stop(&mut self) { if let Some(s)=self.sink.take(){s.stop();} self.stream=None; self.peaks.clear();self.duration=0.0; }
}
