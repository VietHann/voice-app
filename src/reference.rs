use anyhow::{bail,Result};
use std::path::Path;
pub fn validate_wav(path:&Path)->Result<()>{
    let mut reader=hound::WavReader::open(path)?;
    let spec=reader.spec();
    if spec.sample_rate==0||spec.channels==0{bail!("Invalid WAV metadata");}
    let seconds=reader.duration() as f64/spec.sample_rate as f64;
    if !(1.0..=120.0).contains(&seconds){bail!("Reference WAV must be 1–120 seconds");}
    let mut energy=0.0_f64;let mut peak=0.0_f64;let mut n=0_u64;
    let mut sample=|v:f64|{energy+=v*v;peak=peak.max(v.abs());n+=1;};
    match spec.sample_format {
        hound::SampleFormat::Float=>for s in reader.samples::<f32>(){let v=s? as f64;if !v.is_finite(){bail!("Non-finite audio");}sample(v);},
        hound::SampleFormat::Int=>{if !(1..=32).contains(&spec.bits_per_sample){bail!("Unsupported WAV bit depth");}
            let scale=2_f64.powi(spec.bits_per_sample as i32-1);
            for s in reader.samples::<i32>(){sample(s? as f64/scale);}
        }
    }
    if n==0||peak<0.002||(energy/n as f64).sqrt()<0.0005{bail!("Reference WAV appears silent");}
    Ok(())
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn rejects_silence(){
        let d=tempfile::tempdir().unwrap();let p=d.path().join("silent.wav");
        let mut w=hound::WavWriter::create(&p,hound::WavSpec{channels:1,sample_rate:8000,bits_per_sample:16,sample_format:hound::SampleFormat::Int}).unwrap();
        for _ in 0..8000{w.write_sample(0i16).unwrap();}w.finalize().unwrap();
        assert!(validate_wav(&p).is_err());
    }
}
