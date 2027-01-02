//! Iris skyline with two suspended trains, one on either side of the interchange.
use super::{Art, Theme, ink, mix};

impl Art<'_> {
    pub(super) fn iris(&mut self,t:&Theme) {
        let violet=|f| ink(mix(t.surface,t.pal.accent,f));
        let glow=|f| ink(mix(t.pal.accent,t.pal.text,f));
        const SPIRES:[(i32,i32);2]=[(32,25),(96,20)];
        let cx=(SPIRES[0].0+SPIRES[1].0)/2;
        // The far ring passes behind the planet. Keep both ring tips and
        // the shaded limb centred on the dip between the two spires.
        for front in [false,true] {
            if front {
                for dy in -12..=12 {
                    let r=((153-dy*dy) as f32).sqrt() as i32;
                    self.rect(cx-r,16+dy,2*r+1,1,violet(0.54));
                    let shadow=((dy+12)/5).min(r);
                    self.rect(cx-r,16+dy,2*r+1-shadow,1,violet(0.90));
                }
                self.disk(cx-3,13,7,glow(0.22));
                for (dx,y,w) in [(-8,10,7),(-5,11,10),(-10,15,8),(3,15,4),(-2,21,7)] {
                    self.rect(cx+dx,y,w,1,glow(0.45));
                }
            }
            for dx in -24i32..=24 {
                let d=(1.-(dx*dx) as f32/576.).sqrt()*4.5;
                let y=(16.-dx as f32*0.34+if front {d} else {-d}).round() as i32;
                if front && dx*dx+(y-15)*(y-15)<144 {
                    self.rect(cx+dx,y+1,1,2,violet(0.39));
                }
                let thick=if dx.abs()>=23 {3} else {1};
                self.rect(cx+dx,y-thick/2,1,thick,glow(if front {0.94} else {0.46}));
            }
        }
        self.ridge(&[(-20,57),(4,44),(16,38),(24,39),(39,32),(54,39),(68,34),
                     (73,36),(89,27),(114,38),(124,47),(139,57)],violet(0.19));
        for (x,top,w) in [(0,44,6),(9,38,5),(17,34,8),(26,30,6),(33,34,9),
                          (43,32,5),(51,37,8),(61,33,5),(66,36,8),(75,30,5),
                          (81,24,6),(89,29,8),(99,32,6),(108,30,5),(115,39,7),(124,46,6)] {
            self.rect(x,top,w,58-top,violet(0.37));
            self.rect(x,top,1,58-top,violet(0.53));
            for j in (top+2..47).step_by(4) {
                self.rect(x+2,j,2,1,violet(0.73));
            }
        }
        for (x,y) in SPIRES {
            self.rect(x,y-5,1,14,violet(0.87));
            self.rect(x,y-5,1,1,glow(0.92));
            self.rect(x-1,y,3,7,violet(0.75));
            self.rect(x-2,y+4,5,4,glow(0.32));
        }
        self.transit(t);
    }

    fn iris_blocks(&mut self,t:&Theme,blocks:&[(i32,i32,i32)]) {
        let violet=|f| ink(mix(t.surface,t.pal.accent,f));
        let glow=|f| ink(mix(t.pal.accent,t.pal.text,f));
        for &(x,top,w) in blocks {
            // Windows along the line sit in shade. Leave the bright
            // highlights for the train and the two towers flanking it.
            let recessed=(46..82).contains(&x);
            self.rect(x,top,w,58-top,violet(if recessed {0.19} else {0.30}));
            let side=if x<60 {x+w-2} else {x};
            self.rect(side,top,2,58-top,violet(if recessed {0.32} else {0.52}));
            self.rect(if x<60 {side+1} else {side},top,1,58-top,violet(if recessed {0.50} else {0.76}));
            self.rect(x,top,w,1,violet(if recessed || top>=45 {0.62} else {0.91}));
            if top<35 {
                self.rect(x+1,top+4,w-2,1,violet(0.45));
                self.rect(x+1,top+10,w-2,1,violet(0.41));
            }
            for y in (top+2..54).step_by(3) {
                for dx in (2..w-2).step_by(2) {
                    let light=match (x+dx*3+y*2).rem_euclid(7) {
                        0..=3 if recessed => violet(0.64),
                        0|1 if y<42 => glow(0.76), 0 if y>46 => glow(0.34),
                        0..=3 => violet(0.81), _ => violet(0.16),
                    };
                    self.rect(x+dx,y,1,1,light);
                }
            }
        }
    }

    // Two suspended lines at different depths share a central tower.
    fn transit(&mut self,t:&Theme) {
        let v=|p|ink(mix(t.surface,t.pal.accent,p));
        let g=|p|ink(mix(t.pal.accent,t.pal.text,p));
        let lamp=ink(mix(t.pal.text,t.online,0.64));
        let rose=ink(mix(t.online,t.exit,0.30));
        // Keep the night sky and two observation towers from Iris.
        self.ridge(&[(-22,57),(3,47),(17,42),(31,39),(46,43),(57,45),
                     (75,43),(92,37),(110,42),(125,49),(141,57)],v(0.13));
        self.iris_blocks(t,&[(1,46,7),(20,37,7),(38,39,6),(102,36,7),(119,46,5)]);
        for (x,y,w) in [(21,36,3),(39,38,2),(104,35,3),(113,40,2)] {
            self.rect(x,y,w,1,v(0.60));
        }
        // A street recedes below the overhead lines.
        self.ridge(&[(-22,57),(-7,52),(4,48),(17,53),(27,49),(38,50),(46,55),
                     (49,57),(55,57),(63,55),(74,53),(80,51),(92,53),(113,48),
                     (127,54),(141,57)],v(0.18));
        for (x,y,w) in [(5,48,6),(23,49,8),(34,48,6),(41,51,7),(78,49,6),(88,47,7),(100,49,8),(116,50,5)] {
            self.rect(x,y,w,58-y,v(0.21));
            self.rect(x,y,w,1,v(0.44));
            self.rect(x+1,y+2,1+w%2,1,v(0.63));
        }
        self.iris_blocks(t,&[(40,36,8),(49,39,6),(57,41,5),(64,38,6),(72,36,8),(81,32,6)]);
        for i in 0..10 {
            self.rect(62-i*2,48+i,4*i+1,1,v(0.08));
            for sign in [-1,1] {
                let x=62+sign*2*i;
                self.rect(x,48+i,2,1,v(0.56));
                if i%2==0 {self.rect(62+sign*i,48+i,1,1,v(0.52));}
                if i%3==1 {self.rect(x-sign*3,48+i,2,1,if sign<0 {rose} else {lamp});}
            }
        }
        self.guide(t,30,65,32);
        self.car(t,40,32,10,false,false);
        self.car(t,51,32,9,true,false);
        self.iris_blocks(t,&[(36,31,4),(45,44,8),(59,31,7),(81,29,7)]);
        self.rect(61,30,3,1,g(0.55));
        for y in (33..46).step_by(3) {self.rect(61,y,1,2,rose);}
        self.guide(t,60,92,40);
        self.rect(64,40,1,8,v(0.70));
        self.rect(65,40,1,8,v(0.33));
        self.car(t,67,40,11,false,true);
        self.car(t,79,40,11,true,true);
        self.iris_blocks(t,&[(56,37,5),(89,34,5),(70,51,9)]);
        self.iris_blocks(t,&[(-8,49,6),(10,41,9),(28,32,9),(92,27,9),(111,41,7)]);
    }

    fn guide(&mut self,t:&Theme,a:i32,b:i32,j:i32) {
        let v=|p|ink(mix(t.surface,t.pal.accent,p));
        for x in a..=b {
            self.rect(x,j-1,1,4,ink(t.pal.bg));
            self.rect(x,j,1,1,v(if (x-a)%9==0 {0.39} else {0.77}));
            self.rect(x,j+1,1,1,v(0.22));
        }
    }

    // The hangers sit between the guide beam and the lit car roof.
    fn car(&mut self,t:&Theme,x:i32,y:i32,w:i32,front:bool,warm:bool) {
        let v=|p|ink(mix(t.surface,t.pal.accent,p));
        let g=|p|ink(mix(t.pal.accent,t.pal.text,p));
        let lamp=ink(mix(t.pal.text,if warm {t.exit} else {t.online},0.55));
        for i in [x+2,x+w-4] {
            self.rect(i-1,y+1,4,1,v(0.61));
            self.rect(i,y+2,2,2,v(0.83));
        }
        self.rect(x-1,y+4,w+2,4,ink(t.pal.bg));
        self.rect(x,y+4,w,5,ink(t.pal.bg));
        self.rect(x+1,y+4,w-2,1,g(0.31));
        self.rect(x,y+7,w-1,1,v(0.82));
        for i in 1..w-1 {
            if i%3!=0 {self.rect(x+i,y+5,1,1,lamp);}
            if i%3==1 {self.rect(x+i,y+6,1,1,v(0.49));}
        }
        if front {
            self.rect(x+w-3,y+5,3,2,v(0.13));
            self.rect(x+w-2,y+7,2,1,g(1.));
            self.rect(x+w-1,y+6,1,1,g(0.47));
        } else {self.rect(x,y+7,1,1,ink(t.exit));}
    }
}

#[cfg(test)]
#[test]
fn iris_both_trains_hang_from_their_beams_between_intact_towers() {
    let (w,h)=super::super::forest::SIZE;
    let mut px=vec![0;(w*h) as usize];
    let t=&super::super::super::THEMES[3];
    Art(&mut px,w).iris(t);
    let at=|x:i32,y:i32|px[(y*w+x+(w-120)/2) as usize];
    let violet=|p|ink(mix(t.surface,t.pal.accent,p));
    for (x,y) in [(42,32),(53,32),(70,40),(81,40)] {
        assert_eq!(at(x,y),violet(0.77));
        assert_eq!(at(x,y+1),violet(0.61));
        for dy in [2,3] {assert_eq!(at(x,y+dy),violet(0.83));}
        assert_eq!(at(x,y+4),ink(mix(t.pal.accent,t.pal.text,0.31)));
    }
    for (x,y) in [(32,20),(96,15)] {
        assert_eq!(at(x,y),ink(mix(t.pal.accent,t.pal.text,0.92)));
    }
}
