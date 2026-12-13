//! Compact branded header and native window commands.
use crate::theme;
use eframe::egui::{self, Color32, FontId, Stroke, Vec2, Pos2, Rect, Sense, Align2, TextureHandle};

pub const HEIGHT: f32 = 64.0;

fn hash(x: i32, y: i32) -> f32 {
    let mut n = (x as u32).wrapping_mul(374761393) ^ (y as u32).wrapping_mul(668265263);
    n = (n ^ (n >> 13)).wrapping_mul(1274126177);
    (n ^ (n >> 16)) as f32 / u32::MAX as f32
}

fn noise(x: f32, y: f32) -> f32 {
    let ix = x.floor() as i32;
    let iy = y.floor() as i32;
    let smooth = |t:f32| t*t*(3.0-2.0*t);
    let fx = smooth(x-x.floor()); let fy = smooth(y-y.floor());
    let mix = |a:f32,b:f32,t:f32| a+(b-a)*t;
    mix(mix(hash(ix,iy),hash(ix+1,iy),fx),
        mix(hash(ix,iy+1),hash(ix+1,iy+1),fx),fy)
}

fn rock(x:f32,y:f32) -> f32 {
    let u=x*0.033+y*0.11;
    let v=y*0.044;
    noise(u,v)*0.54 + noise(u*2.7,v*3.1)*0.25
        + noise(u*8.0,v*9.0)*0.13 + noise(u*24.0,v*22.0)*0.08
}

/// Original procedural slate artwork, generated once, not cut from the mockup.
pub fn banner(ctx: &egui::Context) -> TextureHandle {
    const W: usize=1024;
    const H: usize=112;
    let mut pixels=Vec::with_capacity(W*H*4);
    for iy in 0..H {
        for ix in 0..W {
            let x=ix as f32; let y=iy as f32;
            let h=rock(x,y);
            let slope=(rock(x-1.6,y-1.0)-h)*135.0;
            let fracture = y - (H as f32*0.97 - (x-500.0)*0.17
                + (noise(x*0.018,3.0)-0.5)*22.0);
            let glow=(-fracture.abs()/9.0).exp();
            let core=(-fracture.abs()/1.6).exp();
            let active=((x-360.0)/130.0).clamp(0.0,1.0)*((1000.0-x)/100.0).clamp(0.0,1.0);
            let fade=((x-45.0)/430.0).clamp(0.0,1.0);
            let mineral= (h*31.0+slope+hash(ix as i32,iy as i32)*7.0).clamp(0.0,55.0);
            let ridge=(1.0-((h*12.0).fract()-0.5).abs()*2.0).powi(5)*9.0;
            let shade=(mineral+ridge)*fade;
            let to_byte=|n:f32| n.clamp(0.0,255.0) as u8;
            pixels.extend_from_slice(&[
                to_byte(13.0+shade*0.72+core*36.0*active),
                to_byte(18.0+shade+glow*54.0*active+core*125.0*active),
                to_byte(23.0+shade*1.14+glow*80.0*active+core*150.0*active),255
            ]);
        }
    }
    ctx.load_texture("xar-slate-banner",egui::ColorImage::from_rgba_unmultiplied([W,H],&pixels),
        egui::TextureOptions::LINEAR)
}

fn button(ui:&mut egui::Ui,rect:Rect,id:&str,label:&str,kind:&str,maximized:bool)->bool {
    let response=ui.interact(rect,ui.id().with(id),Sense::click()).on_hover_text(label);
    let p=ui.painter();
    if response.hovered() {
        p.rect_filled(rect,4,if kind=="close" {Color32::from_rgb(152,48,57)} else {Color32::from_rgb(45,57,65)});
    }
    let c=rect.center();
    let stroke=Stroke::new(1.4,theme::TEXT);
    match kind {
        "min" => {p.line_segment([c+egui::vec2(-5.0,0.0),c+egui::vec2(5.0,0.0)],stroke);}
        "max" => {
            let r=Rect::from_center_size(c,egui::vec2(10.0,10.0));
            if maximized {
                p.rect_stroke(r.translate(egui::vec2(2.5,-2.5)),0,stroke,egui::StrokeKind::Inside);
                p.rect_filled(r,0,theme::PANEL);
            }
            p.rect_stroke(r,0,stroke,egui::StrokeKind::Inside);
        }
        _ => {
            p.line_segment([c+egui::vec2(-4.5,-4.5),c+egui::vec2(4.5,4.5)],stroke);
            p.line_segment([c+egui::vec2(-4.5,4.5),c+egui::vec2(4.5,-4.5)],stroke);
        }
    }
    response.clicked()
}

pub fn show(ctx:&egui::Context,texture:&TextureHandle,product:&str,version:&str,subtitle:&str,german:bool)->Option<bool>{
    let mut language=None;
    egui::TopBottomPanel::top("xar_header").exact_height(HEIGHT)
        .frame(egui::Frame::default().fill(theme::WINDOW)).show(ctx,|ui|{
        let (r,_)=ui.allocate_exact_size(egui::vec2(ui.available_width(),HEIGHT),Sense::hover());
        let p=ui.painter();
        p.rect_filled(r,0,theme::WINDOW);
        let art=Rect::from_min_max(egui::pos2((r.right()-800.0).max(r.left()+250.0),r.top()),r.right_bottom());
        if art.width()>0.0 {
            p.image(texture.id(),art,Rect::from_min_max(Pos2::ZERO,egui::pos2(1.0,1.0)),Color32::WHITE);
        }
        p.line_segment([r.left_bottom(),r.right_bottom()],Stroke::new(1.0,theme::BORDER));
        theme::logo(p,Rect::from_min_size(r.left_top()+egui::vec2(18.0,12.0),egui::vec2(40.0,40.0)));
        let name=product.strip_suffix("Xar").unwrap_or(product);
        let name_pos=r.left_top()+egui::vec2(68.0,32.0);
        let base=p.text(name_pos,Align2::LEFT_CENTER,name,FontId::proportional(27.0),theme::TITLE);
        let mark=p.text(egui::pos2(base.right(),name_pos.y),Align2::LEFT_CENTER,"Xar",FontId::proportional(27.0),theme::CYAN);
        let version_rect=p.text(egui::pos2(mark.right()+12.0,name_pos.y+2.0),Align2::LEFT_CENTER,version,FontId::proportional(11.0),theme::MUTED);
        let right=r.right()-6.0;
        let controls_y=r.top()+4.0;
        let control=|i:f32| Rect::from_min_size(egui::pos2(right-i*34.0,controls_y),egui::vec2(32.0,25.0));
        let maximized=ctx.input(|i|i.viewport().maximized.unwrap_or(false));
        // Reserve the entire control area before registering the draggable region.
        let drag=Rect::from_min_max(r.min,egui::pos2(right-115.0,r.bottom()));
        let response=ui.interact(drag,ui.id().with("drag"),Sense::click_and_drag());
        if response.double_clicked(){ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));}
        else if response.drag_started(){ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);}
        if right-version_rect.right()>510.0{
            ui.painter().text(egui::pos2(version_rect.right()+20.0,name_pos.y+1.0),Align2::LEFT_CENTER,subtitle,FontId::proportional(12.0),theme::MUTED);
        }
        if button(ui,control(1.0),"close",if german{"Schließen"}else{"Close"},"close",maximized){ctx.send_viewport_cmd(egui::ViewportCommand::Close);}
        if button(ui,control(2.0),"max",if german{"Maximieren / Wiederherstellen"}else{"Maximize / Restore"},"max",maximized){ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));}
        if button(ui,control(3.0),"min",if german{"Minimieren"}else{"Minimize"},"min",maximized){ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));}
        for (index,de,label) in [(0.0,false,"EN"),(1.0,true,"DE")] {
            let rect=Rect::from_min_size(egui::pos2(right-42.0-index*48.0,r.top()+33.0),egui::vec2(42.0,24.0));
            let hit=ui.interact(rect,ui.id().with(label),Sense::click());
            let selected=de==german;
            ui.painter().rect(rect,5,theme::FIELD,Stroke::new(1.0,if selected||hit.hovered(){theme::CYAN}else{theme::BORDER}),egui::StrokeKind::Inside);
            ui.painter().text(rect.center(),Align2::CENTER_CENTER,label,FontId::proportional(12.0),theme::TEXT);
            if hit.clicked(){language=Some(de);}
        }
    });
    language
}

/// Native resize commands on the eight borders of the undecorated viewport.
pub fn resize_edges(ctx:&egui::Context){
    use egui::{CursorIcon as C, ResizeDirection as D};
    if ctx.input(|i|i.viewport().maximized.unwrap_or(false)){return;}
    let r=ctx.screen_rect();
    let b=5.0;let corner=12.0;
    let edges=[
        ("nw",Rect::from_min_size(r.min,Vec2::splat(corner)),D::NorthWest,C::ResizeNwSe),
        ("ne",Rect::from_min_size(egui::pos2(r.right()-corner,r.top()),Vec2::splat(corner)),D::NorthEast,C::ResizeNeSw),
        ("sw",Rect::from_min_size(egui::pos2(r.left(),r.bottom()-corner),Vec2::splat(corner)),D::SouthWest,C::ResizeNeSw),
        ("se",Rect::from_min_size(r.max-Vec2::splat(corner),Vec2::splat(corner)),D::SouthEast,C::ResizeNwSe),
        ("n",Rect::from_min_max(r.min+egui::vec2(corner,0.0),egui::pos2(r.right()-corner,r.top()+b)),D::North,C::ResizeVertical),
        ("s",Rect::from_min_max(egui::pos2(r.left()+corner,r.bottom()-b),r.max-egui::vec2(corner,0.0)),D::South,C::ResizeVertical),
        ("w",Rect::from_min_max(r.min+egui::vec2(0.0,corner),egui::pos2(r.left()+b,r.bottom()-corner)),D::West,C::ResizeHorizontal),
        ("e",Rect::from_min_max(egui::pos2(r.right()-b,r.top()+corner),r.max-egui::vec2(0.0,corner)),D::East,C::ResizeHorizontal),
    ];
    for (name,rect,direction,cursor) in edges {
        egui::Area::new(egui::Id::new(("resize",name))).order(egui::Order::Foreground)
            .fixed_pos(rect.min).movable(false).constrain(false).show(ctx,|ui|{
            let (_,hit)=ui.allocate_exact_size(rect.size(),Sense::click_and_drag());
            let hit=hit.on_hover_cursor(cursor);
            if hit.drag_started(){ctx.send_viewport_cmd(egui::ViewportCommand::BeginResize(direction));}
        });
    }
}
