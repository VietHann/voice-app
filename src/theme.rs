use eframe::egui::{self, Color32, FontId, Stroke, Vec2};
pub const GROUND:Color32=Color32::from_rgb(15,16,18);
pub const SURFACE:Color32=Color32::from_rgb(22,24,28);
pub const RAISED:Color32=Color32::from_rgb(31,34,40);
pub const HOVER:Color32=Color32::from_rgb(43,46,53);
pub const INK:Color32=Color32::from_rgb(236,238,242);
pub const MUTED:Color32=Color32::from_rgb(165,173,185);
pub const BORDER:Color32=Color32::from_rgb(58,63,73);
pub const ACCENT:Color32=Color32::from_rgb(170,191,255);
pub const ACTION:Color32=Color32::from_rgb(170,191,255);
pub const ACTION_INK:Color32=Color32::from_rgb(15,16,18);
pub const SUCCESS:Color32=Color32::from_rgb(126,218,172);
pub const WARNING:Color32=Color32::from_rgb(246,201,118);
pub const DANGER:Color32=Color32::from_rgb(250,154,154);
pub const SELECT:Color32=Color32::from_rgb(55,65,94);
pub const SPACE:f32=8.0;
pub const CONTROL:f32=40.0;
pub const FAST:f32=0.12;
pub const BASE:f32=0.18;
pub const TITLE:f32=26.0;
pub fn apply(ctx:&egui::Context,reduce_motion:bool){
    let mut v=egui::Visuals::dark();
    v.panel_fill=GROUND;v.window_fill=SURFACE;v.faint_bg_color=SURFACE;
    v.extreme_bg_color=SURFACE;v.override_text_color=Some(INK);
    v.widgets.noninteractive.bg_fill=SURFACE;v.widgets.noninteractive.bg_stroke=Stroke::new(1.0,BORDER);
    v.widgets.noninteractive.fg_stroke=Stroke::new(1.0,MUTED);
    v.widgets.inactive.bg_fill=RAISED;v.widgets.inactive.weak_bg_fill=RAISED;v.widgets.inactive.bg_stroke=Stroke::new(1.0,BORDER);
    v.widgets.inactive.fg_stroke=Stroke::new(1.0,INK);
    v.widgets.hovered.bg_fill=HOVER;v.widgets.hovered.weak_bg_fill=HOVER;v.widgets.hovered.bg_stroke=Stroke::new(1.0,ACCENT);
    v.widgets.hovered.fg_stroke=Stroke::new(1.0,INK);
    v.widgets.active.bg_fill=SELECT;v.widgets.active.weak_bg_fill=SELECT;v.widgets.active.bg_stroke=Stroke::new(2.0,ACCENT);
    v.widgets.active.fg_stroke=Stroke::new(1.0,INK);
    v.selection.bg_fill=SELECT;v.selection.stroke=Stroke::new(1.0,ACCENT);
    v.error_fg_color=DANGER;v.warn_fg_color=WARNING;v.hyperlink_color=ACCENT;
    ctx.set_visuals(v);
    ctx.style_mut(|s|{
        s.animation_time=if reduce_motion{0.10}else{FAST};
        s.spacing.item_spacing=Vec2::splat(SPACE);
        s.spacing.button_padding=Vec2::new(12.0,8.0);
        s.spacing.interact_size.y=36.0;
        s.text_styles.insert(egui::TextStyle::Heading,FontId::proportional(TITLE));
        s.text_styles.insert(egui::TextStyle::Body,FontId::proportional(15.0));
        s.text_styles.insert(egui::TextStyle::Button,FontId::proportional(14.0));
        s.text_styles.insert(egui::TextStyle::Small,FontId::proportional(12.0));
        s.text_styles.insert(egui::TextStyle::Monospace,FontId::monospace(12.0));
    });
}
pub fn primary(label:&str)->egui::Button<'_>{
    egui::Button::new(egui::RichText::new(label).strong().color(ACTION_INK)).fill(ACTION).min_size(Vec2::new(180.0,CONTROL))
}
pub fn heading(ui:&mut egui::Ui,title:&str,description:&str){
    ui.heading(title);ui.label(egui::RichText::new(description).color(MUTED));ui.add_space(SPACE);
}
pub fn panel()->egui::Frame{
    egui::Frame::new().fill(SURFACE).stroke(Stroke::new(1.0,BORDER))
        .inner_margin(egui::Margin::same(16)).corner_radius(egui::CornerRadius::same(12))
}
pub fn indicator(ui:&mut egui::Ui,ready:bool,busy:bool,owned:bool,reduced:bool,engine:&str){
    let t=ui.ctx().animate_bool_with_time(egui::Id::new("gpu-ready-motion"),ready,if reduced{0.1}else{BASE});
    let color=if busy{WARNING}else{Color32::from_rgb(
        egui::lerp(MUTED.r() as f32..=SUCCESS.r() as f32,t) as u8,
        egui::lerp(MUTED.g() as f32..=SUCCESS.g() as f32,t) as u8,
        egui::lerp(MUTED.b() as f32..=SUCCESS.b() as f32,t) as u8)};
    let (r,_)=ui.allocate_exact_size(Vec2::splat(12.0),egui::Sense::hover());
    ui.painter().circle_filled(r.center(),4.0,color);
    let label=if busy{"Đang xử lý".into()}else if ready{format!("{engine} sẵn sàng")}else if owned{"Cần kiểm tra".into()}else{format!("{engine} tắt")};
    ui.label(egui::RichText::new(label).color(color));
}
