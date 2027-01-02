//! Soft reflections orbit the held control as the colour diffuses through it.
//! The existing button is the only clip. There is no moving stroke or glass rim.
use super::RECT;

pub(super) fn smooth(x:f32) -> f32 {
    let v=x.clamp(0.,1.);
    v*v*(3.-2.*v)
}
// Broad elliptical pools. The slope vanishes at the centre and the edge.
fn pool(u:f32,v:f32) -> f32 {
    (1.-u*u-v*v).max(0.).powi(3)
}

// Same format as glass::dib. Preserve the mask byte, including on mini.
fn mix(a:u32,b:u32,k:f32) -> u32 {
    let v=(k*256.+0.5) as u32;
    let rb=((a&0xff00ff)*(256-v)+(b&0xff00ff)*v+0x800080)>>8;
    let g=((a&0xff00)*(256-v)+(b&0xff00)*v+0x8000)>>8;
    (a&0xff00_0000)|(rb&0xff00ff)|(g&0xff00)
}

pub(super) struct Wave {
    pub button:RECT, pub radius:f32, pub time:f32, pub opacity:f32, pub tint:u32, pub dark:bool,
}

impl Wave {
    // All coordinates are local to the same RECT as the pointer hit test.
    // Keep the distance to the outline out of the lighting. Its gradient
    // reverses on the midline, leaving a crease when opposing edges meet.
    pub fn paint(&self, pixels:&mut [u32], stride:usize) {
        let b=self.button;
        let (w,h)=((b.right-b.left) as usize,(b.bottom-b.top) as usize);
        let t=self.time;
        if self.opacity<=0. || w==0 || h==0 {return;}
        let (cx,cy)=(w as f32*0.5,h as f32*0.5);
        let radius=self.radius.min(cx).min(cy);
        // A still press turns into a diffuse spiral. Ease angular velocity
        // in from zero and let the centre lead the tips of the streams.
        let gather=smooth(t/0.43);
        let join=smooth((t-0.20)/0.70);
        let wash=smooth((t-0.53)/0.47);
        let fade=1.-wash;
        let (sy,sx)=(std::f32::consts::TAU*(1.12*smooth(t)-0.13)).sin_cos();
        let orbit=0.95*(1.-join);
        let twist=0.58*gather*(1.-0.65*join);
        let white=mix(self.tint,0xffffff,0.79);
        let pale=mix(self.tint,0xffffff,0.32);
        for (y,row) in pixels.chunks_mut(stride).take(h).enumerate() {
            let py=y as f32+0.5-cy;
            let v=py/cy;
            let qy=py.abs()-cy+radius;
            for (x,p) in row.iter_mut().take(w).enumerate() {
                let px=x as f32+0.5-cx;
                let u=px/cx;
                let qx=px.abs()-cx+radius;
                let arc=qx.max(0.).powi(2)+qy.max(0.).powi(2);
                let d=radius-arc.sqrt()-qx.max(qy).min(0.);
                if d<=0. {continue;}
                let clip=self.opacity*d.min(1.);
                // Rational half-angle rotation. No per-pixel trigonometry
                // or per-frame textures. Shade only the captured button.
                // Compress the vertical coordinate on these wide, shallow
                // buttons so the crossing streams never form a hard seam.
                let v=v*0.43;
                let r2=u*u+v*v;
                let k=twist*r2;
                let c=(1.-k*k)/(1.+k*k);
                let s=k*(1.+c);
                let x=u*sx+v*sy;
                let y=v*sx-u*sy;
                let x1=c*x-s*y;
                let y1=s*x+c*y;
                let a=pool((x1-orbit)*1.12,y1*0.88);
                let b=pool((x1+orbit)*1.12,y1*0.88);
                let mist=pool(x1*0.88,(y1+orbit)*1.16)+pool(x1*0.88,(y1-orbit)*1.16);
                let edges=smooth((r2-0.10)*1.14);
                let glow=clip*gather*(0.39*wash+fade*(0.12*edges+0.16*(a+b)+0.085*mist));
                let highlight=clip*gather*fade*(0.21*a+0.16*b+0.075*mist);
                let peak=((*p>>16)&255).max((*p>>8)&255).max(*p&255) as f32;
                let glyph=if self.dark {smooth((peak-112.)/72.)} else {smooth((162.-peak)/85.)};
                let light=1.-0.96*glyph;
                let press=if self.dark {0xffffff} else {0};
                let base=mix(*p,press,light*clip*0.085*fade);
                let mut color=mix(base,self.tint,light*glow);
                color=mix(color,white,light*highlight);
                let sheen=pool((u+0.47*sy)*0.79,(v-0.46*sx)*0.68);
                color=mix(color,pale,light*clip*0.22*wash*(1.-t)*sheen);
                if self.dark {
                    color=mix(color,0xffffff,glyph*(0.69*glow+0.58*highlight));
                }
                *p=color;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const BG:u32=0x5a252825;

    fn sample(w:usize,h:usize,time:f32,tint:u32)->Vec<u32> {
        let wave=Wave {button:RECT{left:4,top:2,right:4+w as i32,bottom:2+h as i32},
            radius:18.,dark:true,tint,time,opacity:1.};
        let stride=w+12;
        let mut px=vec![BG;stride*(h+4)];
        wave.paint(&mut px[stride*2+4..],stride);
        for (i,&p) in px.iter().enumerate() {
            let (x,y)=(i%stride,i/stride);
            if !(4..4+w).contains(&x) || !(2..2+h).contains(&y) {assert_eq!(p,BG);}
            assert_eq!(p>>24,BG>>24);
        }
        assert_eq!(px[stride*2+4],BG);
        px
    }

    #[test]
    fn first_frame_has_feedback_and_late_release_returns_to_clean_pixels() {
        for tint in [0x53b559,0xe8636b] {
            let mut px=vec![BG;180*60];
            let mut wave=Wave {button:RECT{left:0,top:0,right:180,bottom:60},
                radius:14.,dark:true,tint,time:0.,opacity:1.};
            wave.paint(&mut px,180);
            assert!(px.iter().any(|&p|p!=BG));
            assert_eq!(px[30*180+90],px[30*180+12]);
            wave.time=0.98;
            wave.opacity=0.;
            px.fill(BG);
            wave.paint(&mut px,180);
            assert!(px.iter().all(|&p|p==BG));
        }
    }

    #[test]
    fn reflections_build_gradually_after_the_stationary_press() {
        let start=sample(318,84,0.,0x53b559);
        let distance=|time| {
            let frame=sample(318,84,time,0x53b559);
            start.iter().zip(frame).flat_map(|(&a,b)| [0,8,16].map(move |s|
                ((a>>s)&255u32).abs_diff((b>>s)&255u32))).max().unwrap()
        };
        // At +50 ms a highlight must still be barely perceptible.
        assert!(distance(0.025)<=2);
        assert!(distance(0.10)<distance(0.23));
        assert!(distance(0.23)<distance(0.38));
    }

    #[test]
    fn edges_lead_the_middle_and_stay_inside_the_hit_box() {
        for (w,h,tint) in [(318,84,0x53b559),(444,63,0xe8636b),(177,51,0xd95153)] {
            let stride=w+12;
            let early=sample(w,h,0.13,tint);
            for (x,y) in [(2,h/2),(w-3,h/2),(w/2,2),(w/2,h-3)] {
                assert_ne!(early[(y+2)*stride+x+4],BG);
            }
            let center=(h/2+2)*stride+w/2+4;
            assert_eq!(early[center],sample(w,h,0.,tint)[center]);
            let full=sample(w,h,1.,tint);
            assert_eq!(full[center],full[center+w/3]);
            let final_color=sample(w,h,1.,tint)[center];
            let red=final_color>>16 & 255;
            let green=final_color>>8 & 255;
            assert_eq!(red>green,tint!=0x53b559);
        }
    }

    #[test]
    fn reflections_merge_without_a_dark_centre_seam() {
        for (w,h,tint,shift) in [(318,84,0x53b559,8),(444,63,0xe8636b,16)] {
            let stride=w+12;
            // Flat input isolates lighting from letters and paper grain.
            for frame in 0..=240 {
                let px=sample(w,h,frame as f32/240.,tint);
                let channel=|i:usize| ((px[i]>>shift)&255) as i32;
                for x in w/8..7*w/8 {
                    let i=(h/2+2)*stride+x+4;
                    let dip=channel(i-5*stride)+channel(i+5*stride)-2*channel(i);
                    assert!(dip<=6,"centre seam at frame {frame}, x={x}, dip={dip}/2");
                }
            }
        }
    }

    #[test]
    fn both_halves_move_continuously_at_the_end() {
        for t in [1.58,1.88] {
            let mut last=sample(318,84,(t-0.05)/2.,0x53b559);
            for i in -4..=5 {
                let next=sample(318,84,(t+i as f32/100.)/2.,0x53b559);
                for (&a,&b) in last.iter().zip(&next) {
                    for s in [0,8,16] {
                        assert!(((a>>s)&255).abs_diff((b>>s)&255)<=6);
                    }
                }
                assert!(next!=last,"reflections stopped before merging at {t}, {i}");
                last=next;
            }
        }
    }
}
