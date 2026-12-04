use eframe::egui;
pub fn app_icon()->egui::IconData{
    let n=64usize;
    let mut rgba=vec![0;n*n*4];
    let bars=[12.0_f32,22.0,36.0,48.0,31.0,19.0,10.0];
    for y in 0..n{for x in 0..n{
        let xf=x as f32+0.5;let yf=y as f32+0.5;
        let dx=(xf-32.0).abs();let dy=(yf-32.0).abs();
        let rx=(dx-18.0).max(0.0);let ry=(dy-18.0).max(0.0);
        let inside=(rx*rx+ry*ry).sqrt()<=13.0;
        if !inside{continue;}
        let mut color=[22u8,24,28,255];
        for (i,h) in bars.iter().enumerate(){
            let cx=14.0+i as f32*6.0;
            if (xf-cx).abs()<=1.7&&(yf-32.0).abs()<=h/2.0{color=[170,191,255,255];break;}
        }
        let idx=(y*n+x)*4;rgba[idx..idx+4].copy_from_slice(&color);
    }}
    egui::IconData{rgba,width:n as u32,height:n as u32}
}
