//! Bake the sky at the target DPI once, not on every Start or Settings frame.
use super::{Bitmap, ink as opaque, mix};

pub(super) fn with_sky(mut art:Bitmap,w:i32,h:i32,color:u32,n:u8,footer:bool) -> (Bitmap,i32) {
    let ink=super::ink(color);
    let (stride,rows)=super::art_size(n,footer);
    let top=if footer {(h*44/rows+9)/10} else {0};
    if let Some(mut out)=Bitmap::new(w,h+top) {
        // Both DCs own distinct live DIBs. The destination starts transparent.
        if unsafe { art.blit(out.dc,0,top,w,h) } {
            paint_sky(out.pixels(),w,h,top,ink,n,footer);
            return (out,top);
        }
    }
    paint_sky(art.pixels(),stride,rows,0,ink,n,footer);
    (art,0)
}

fn paint_sky(px:&mut [u32],w:i32,h:i32,top:i32,ink:u32,n:u8,footer:bool) {
    let (stride,rows)=super::art_size(n,footer);
    let sky_h=(h*44+rows/2)/rows;
    if n==1 {
        if footer {
            moon(px,w,sky_h,top,ink);
        } else {
            let d=((16*h+22)/44).min(w);
            let x=(w*74/120-d/2).clamp(0,w-d);
            crescent_pixels(px,w,x,(h*5+22)/44,d,ink);
        }
    }
    if n==3 {
        sunset(px,w,h,top);
    }
    let points:&[(i32,i32,f32)]=match (n,footer) {
        (1,true)=>&[(74,1,1.0),(34,16,0.68),(97,16,0.68)],
        (1,false)=>&[(32,19,0.76),(93,13,0.68)],
        (2,true)=>&[(26,13,0.85),(106,12,0.68)],
        (2,false)=>&[(32,15,0.77),(106,7,0.64)],
        (3,_)=>&[(20,13,0.72),(96,12,0.83)],
        _=>&[(19,14,0.83),(107,8,0.70),(40,7,0.60)],
    };
    for &(x,y,size) in points {
        let cx=w/2+((2*(x-60)+1)*w).div_euclid(2*stride);
        let cy=top+(y*2+1)*h/(2*rows);
        let scale=(sky_h as f32/58.*size).max(0.45);
        let r=(6.5*scale).ceil() as i32;
        for j in -r..=r {
            for i in -r..=r {
                let (x,y)=(cx+i,cy+j);
                if (0..w).contains(&x) && (0..h+top).contains(&y) {
                    let p=&mut px[(y*w+x) as usize];
                    if *p==0 { *p=glint(i.abs() as f32/scale,j.abs() as f32/scale,ink); }
                }
            }
        }
    }
}

// Paint into empty sky after scaling. This keeps the two limbs symmetric
// at fractional DPI while the closer cliffs still occlude the bottom.
fn sunset(px:&mut [u32],w:i32,h:i32,top:i32) {
    let (stride,rows)=super::forest::SIZE;
    let t=&super::super::THEMES[2];
    let d=((33*h+rows/2)/rows).min(w);
    // The facing cliffs span x=44..82 and x=44..81 near the equator.
    // Their mean midpoint is 3.25 cells right of centre. Round only once.
    let left=(w-d) as f32*0.5+3.25*w as f32/stride as f32;
    let x0=(left.round() as i32).clamp(0,w-d);
    // The foot of the disk sits four rows behind the distant ridge.
    let y0=top+(7*h+rows/2)/rows;
    for y in 0..d {
        let v=2*y+1-d;
        let band=(2*y+1)*33/(2*d);
        let sun=match band {
            17=>opaque(mix(t.surface,t.pal.accent,0.70)),
            21=>opaque(mix(t.surface,t.pal.accent,0.48)),
            24|25=>opaque(mix(t.surface,t.pal.accent,0.31)),
            28..=30=>opaque(mix(t.surface,t.pal.accent,0.12)),
            31|32=>opaque(mix(t.pal.accent,t.pal.text,0.26)),
            _=>opaque(mix(t.pal.accent,t.pal.text,(32-band) as f32/35.)),
        };
        for x in 0..d {
            let u=2*x+1-d;
            if u*u+v*v>d*d {continue;}
            let p=&mut px[((y0+y)*w+x0+x) as usize];
            if *p==0 { *p=sun; }
        }
    }
}

// One circular cut at (13,7), radius 7.32. Four intermediate values
// trace the full inner arc. Keep the outside hard and both tips bright.
const MOON:[&[u8;21];21]=[
    b".......##++..........",
    b".....###+o-..........",
    b"....###+o............",
    b"...###+o.............",
    b"..####:-.............",
    b".#####o..............",
    b".####+o..............",
    b"#####+o..............",
    b"#####+o..............",
    b"######o..............",
    b"######:-...........-+",
    b"######+o...........o+",
    b"#######+o.........o+#",
    b"########+o-.....-o+##",
    b".########+:ooooo:+##.",
    b".###########+++#####.",
    b"..#################..",
    b"...###############...",
    b"....#############....",
    b".....###########.....",
    b".......#######.......",
];

fn crescent_pixels(pixels:&mut [u32],w:i32,x0:i32,y0:i32,d:i32,ink:u32) {
    let unit=|i:i32| ((2*i+1)*21/(2*d)) as usize;
    for j in 0..d {
        let row=MOON[20-unit(d-1-j)];
        for i in 0..d {
            pixels[((y0+j)*w+x0+i) as usize]=match row[unit(i)] {
                b'#'=>ink, b'+'=>0xff96cea4, b':'=>0xff79a383,
                b'o'=>0xff5a7561, b'-'=>0xff3d4a40, _=>continue,
            };
        }
    }
}

fn moon(pixels:&mut [u32],w:i32,h:i32,top:i32,ink:u32) {
    let d=((16*h+22)/44).min(w);
    crescent_pixels(pixels,w,w/2-d/2,top+(4*h+22)/44,d,ink);
}

// Narrow, unequal rays grow wider near the core. Premultiply their colour
// so the footer texture remains visible through the faint ends.
fn glint(x:f32,y:f32,ink:u32) -> u32 {
    let d=x*x+y*y;
    let ray=|along:f32,across:f32| {
        let v=(1.0-along/6.5).max(0.0);
        v*v*(-across*across*(1.1+along*0.34)).exp()
    };
    let core=(-0.50*d).exp();
    let halo=0.15*(-0.21*d).exp();
    let rays=ray(y,x).max(ray(x*1.27,y));
    let a=((0.88*core+halo+0.84*rays).min(1.)*255.).round() as u32;
    let channel=|shift:u32| {
        let c=((ink>>shift)&255) as f32;
        ((c+(255.-c)*0.63*core)*a as f32/255.).round() as u32
    };
    (a<<24)|(channel(16)<<16)|(channel(8)<<8)|channel(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn crescent_is_connected_and_symmetric_across_dpi_scales() {
        for (w,h) in [(120,39),(136,44),(149,48),(179,58),(240,78),(361,117)] {
            let top=(h+9)/10;
            let mut px=vec![0;(w*(h+top)) as usize];
            moon(&mut px,w,h,top,0xffb8ffca);
            let d=(16*h+22)/44;
            let at=|x:i32,y:i32| ((top+(4*h+22)/44+y)*w+w/2-d/2+x) as usize;
            for y in 0..d {
                for x in 0..d {
                    let p=px[at(x,y)];
                    assert_eq!(p,px[at(d-1-y,d-1-x)]);
                    assert!(p.to_le_bytes()[..3].iter().all(|&b| u32::from(b)<=p>>24));
                }
            }
            let area=px.iter().filter(|&&p|p==0xffb8ffca).count() as i32;
            assert!(area*10>3*d*d && area*100<42*d*d, "crescent area {area} at {d}px");
            assert_eq!(px[at(d/2,d/2)],0);
            assert_eq!(px[at(d/8,d/2)]>>24,255);
            assert!(px.iter().all(|&v| v==0 || v>>24==255));
            if d==21 {
                // No skipped steps on either side of the bend.
                for i in 0..=14 {
                    let half=|p:u32| p!=0 && p!=0xffb8ffca;
                    assert!((0..d).any(|x|half(px[at(x,i)])));
                    assert!((0..d).any(|y|half(px[at(d-1-i,y)])));
                }
            }
            let mut pending=vec![at(d/8,d/2)];
            let stride=w as usize;
            while let Some(i)=pending.pop() {
                if px[i]>>24<128 { continue; }
                px[i]=0;
                pending.extend([i-stride,i-1,i+1,i+stride]);
            }
            assert!(px.iter().all(|&v| v>>24<128), "detached tip at height {h}");
        }
    }

    #[test]
    fn star_rays_taper_into_the_sky_and_preserve_the_forest() {
        for (w,h) in [(145,52),(179,64),(216,77),(290,103),(436,154)] {
            let top=(h*44/58+9)/10;
            let mut px=vec![0;(w*(h+top)) as usize];
            paint_sky(&mut px,w,h,top,0xffb8ffca,1,true);
            for (x,y) in [(29,1),(-51,16),(75,16)] {
                let (cx,cy)=(w/2+(x*w).div_euclid(328),top+(2*y+1)*h/116);
                let at=|i:i32,j:i32| px[((cy+j)*w+cx+i) as usize]>>24;
                assert_eq!(at(0,0),255);
                for i in 1..=cy.min(7) {
                    assert!(at(i,0)<=at(i-1,0) && at(0,i)<=at(0,i-1));
                    assert_eq!(at(i,0),at(-i,0));
                    assert_eq!(at(0,i),at(0,-i));
                }
                if h==77 {
                    assert!(at(1,1)>0 && at(1,1)<at(1,0));
                    assert!(at(0,3)>at(3,0) && at(0,3)<at(0,2));
                    if y==1 { assert_eq!((cx,cy-top),(127,1)); }
                }
            }
            assert!(px[..w as usize].iter().all(|&p|p==0));
            for v in &px {
                assert!(v.to_le_bytes()[..3].iter().all(|&b| u32::from(b)<=v>>24));
            }
            px.fill(0xff003322);
            paint_sky(&mut px,w,h,top,0xffb8ffca,3,true);
            assert!(px.iter().all(|&p|p==0xff003322));
        }
    }

    #[test]
    fn amber_disk_has_round_limbs_and_a_last_lit_band_above_the_hills() {
        for (w,h) in [(145,52),(164,58),(179,64),(216,77),(240,88),(248,91),(290,103),(436,154)] {
            let mut px=vec![0;(w*h) as usize];
            sunset(&mut px,w,h,0);
            let d=(33*h+29)/58;
            let y0=(7*h+29)/58;
            let equator=((y0+d/2)*w) as usize;
            let x0=px[equator..equator+w as usize].iter().position(|&p|p!=0).unwrap() as i32;
            // Keep the solar centre within half a device pixel of the gap.
            assert!(((2*x0+d)*328-341*w).abs()<=328);
            if w==216 {assert_eq!(x0,90);}
            if w==248 {assert_eq!(x0,103);}
            let at=|x:i32,y:i32|px[((y+y0)*w+x+x0) as usize];
            for i in 0..d {
                for j in 0..d {
                    assert_eq!(at(i,j),at(d-1-i,j));
                    assert_eq!(at(i,j)==0,at(j,i)==0);
                }
                assert_ne!(at(d/2,i),0);
            }
            assert_ne!(at(d/2,d-1),at(d/2,d*28/33));
            px.fill(0xff553322);
            sunset(&mut px,w,h,0);
            assert!(px.iter().all(|&p|p==0xff553322));
        }
    }

    #[test]
    fn amber_sun_sets_behind_the_ridge_with_one_last_lit_band() {
        let (w,h)=super::super::forest::SIZE;
        let mut hills=vec![0;(w*h) as usize];
        let t=&super::super::super::THEMES[2];
        super::super::Art(&mut hills,w).vista(3,t);
        let at=|y:i32| (y*w+w/2+2) as usize;
        assert_eq!(hills[at(34)],0);
        let behind=hills[at(38)];
        assert_ne!(behind,0);
        sunset(&mut hills,w,h,0);
        assert_eq!(hills[at(24)],opaque(mix(t.surface,t.pal.accent,0.70)));
        assert_ne!(hills[at(34)],0);
        assert_ne!(hills[at(34)],hills[at(32)]);
        assert_eq!(hills[at(38)],behind);
    }
}
