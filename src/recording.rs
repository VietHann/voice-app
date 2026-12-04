use anyhow::{bail, Context, Result};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::{path::Path, sync::{Arc, Mutex}};
const MAX_SECONDS:usize=30;

pub struct Recording {
    stream:cpal::Stream,
    samples:Arc<Mutex<Vec<i16>>>,
    error:Arc<Mutex<Option<String>>>,
    rate:u32,
    channels:u16,
    max:usize,
}
impl Recording{
    pub fn start()->Result<Self>{
        let dev=cpal::default_host().default_input_device().context("No microphone available")?;
        let cfg=dev.default_input_config()?;
        let rate=cfg.sample_rate().0;
        let channels=cfg.channels();
        let max=rate as usize*channels as usize*MAX_SECONDS;
        let samples=Arc::new(Mutex::new(Vec::new()));
        let error=Arc::new(Mutex::new(None));
        let err=error.clone();
        let on_error=move|e:cpal::StreamError|{if let Ok(mut s)=err.lock(){*s=Some(e.to_string());}};
        let config:cpal::StreamConfig=cfg.clone().into();
        let stream=match cfg.sample_format(){
            cpal::SampleFormat::F32=>{let s=samples.clone();dev.build_input_stream(&config,move|data:&[f32],_|append(&s,data,max,|x|(x.clamp(-1.0,1.0)*32767.0) as i16),on_error,None)?},
            cpal::SampleFormat::I16=>{let s=samples.clone();dev.build_input_stream(&config,move|data:&[i16],_|append(&s,data,max,|x|x),on_error,None)?},
            cpal::SampleFormat::U16=>{let s=samples.clone();dev.build_input_stream(&config,move|data:&[u16],_|append(&s,data,max,|x|(x as i32-32768) as i16),on_error,None)?},
            _=>bail!("Unsupported microphone sample format"),
        };
        stream.play()?;
        Ok(Self{stream,samples,error,rate,channels,max})
    }
    pub fn seconds(&self)->f32{self.samples.lock().map(|s|s.len() as f32/self.rate as f32/self.channels as f32).unwrap_or(0.0)}
    pub fn full(&self)->bool{self.samples.lock().map(|s|s.len()>=self.max).unwrap_or(true)}
    pub fn failed(&self)->bool{self.error.lock().map(|e|e.is_some()).unwrap_or(true)}
    pub fn finish(self,path:&Path)->Result<()>{
        let _=self.stream.pause();
        drop(self.stream);
        if let Some(e)=self.error.lock().map_err(|_|anyhow::anyhow!("Microphone error"))?.clone(){bail!("{e}");}
        let data=self.samples.lock().map_err(|_|anyhow::anyhow!("Recording unavailable"))?;
        let n=data.len()/self.channels as usize*self.channels as usize;
        if n<self.rate as usize*self.channels as usize{bail!("Record at least one second");}
        let mut w=hound::WavWriter::create(path,hound::WavSpec{channels:1,sample_rate:self.rate,bits_per_sample:16,sample_format:hound::SampleFormat::Int})?;
        for frame in data[..n].chunks_exact(self.channels as usize){
            let sum: i64=frame.iter().map(|x|*x as i64).sum();
            w.write_sample((sum/self.channels as i64) as i16)?;
        }
        w.finalize()?;
        Ok(())
    }
}
fn append<T:Copy>(samples:&Mutex<Vec<i16>>,data:&[T],max:usize,convert:impl Fn(T)->i16){
    if let Ok(mut s)=samples.lock(){
        let left=max.saturating_sub(s.len());
        s.extend(data.iter().take(left).copied().map(convert));
    }
}
