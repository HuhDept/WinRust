//! Full-width Start illustrations on the same shoreline grid as Matrix.
use super::{Art, Theme, ink, mix};

impl Art<'_> {
    pub(super) fn vista(&mut self,n:u8,t:&Theme) {
        match n {
            2 => self.glacier(t),
            3 => self.amber(t),
            _ => self.iris(t),
        }
    }

    pub(super) fn ice_moon(&mut self,t:&Theme,x:i32,y:i32) {
        let frost=|f| ink(mix(t.pal.accent,t.pal.text,f));
        // A shallow concavity has its lit wall opposite the light on the
        // globe. Both slopes fall off to the surrounding tone at the rim.
        let basin=|u:f32,v:f32| {
            let edge=(1.-u*u-v*v).max(0.);
            edge*edge*(0.62*u+0.78*v-0.18)
        };
        for dy in -8..=8 {
            let r=((71-dy*dy) as f32).sqrt() as i32;
            for dx in -r..=r {
                let (u,v)=(dx as f32,dy as f32);
                let limb=((u*0.78+v*0.62+1.)/9.).max(0.);
                let large=basin((u+2.9)/3.6,(v+1.6)/3.2);
                let small=basin((u-2.5)/2.1,(v-2.6)/2.);
                let light=0.72-0.32*limb*limb+1.04*large+0.66*small;
                self.rect(x+dx,y+dy,1,1,frost(light));
            }
        }
    }

    fn glacier(&mut self,t:&Theme) {
        let blue=|f| ink(mix(t.surface,t.pal.accent,f));
        let frost=|f| ink(mix(t.pal.accent,t.pal.text,f));
        self.ice_moon(t,82,14);
        self.rect(68,17,7,1,blue(0.72));
        self.rect(89,19,7,1,blue(0.58));
        self.ridge(&[(-20,57),(6,42),(23,27),(29,30),(43,18),(55,29),(73,24),
                     (80,29),(99,21),(115,39),(122,42),(139,57)],blue(0.21));
        // Two receding spurs behind the sunlit face of the central peak.
        self.ridge(&[(0,51),(19,36),(24,35),(38,17),(46,28),(51,25),(72,40),
                     (83,32),(95,23),(104,31),(109,29),(128,50)],blue(0.48));
        self.ridge(&[(23,45),(33,33),(38,17),(46,28),(51,25),(71,40),
                     (87,35),(95,23),(104,31),(109,29),(123,48)],blue(0.32));
        self.ridge(&[(17,48),(38,33),(45,24),(49,22),(59,6),(66,16),(70,18),
                     (76,27),(81,29),(94,43)],blue(0.80));
        self.ridge(&[(30,49),(46,35),(50,31),(51,31),(54,21),(55,22),
                     (59,6),(66,16),(70,18),(76,27),(81,29),(94,43)],blue(0.42));
        self.ridge(&[(48,42),(59,32),(63,21),(66,29),(68,27),(72,34),
                     (75,33),(82,41)],blue(0.60));
        for (x,y,w) in [(38,17,5),(95,23,4),(59,6,10)] {
            for j in 0..w {
                let edge=y+(j*3+1)/2;
                let tongue=(w-j)/2+(j%4)*2;
                self.rect(x-j,edge,1,1+tongue,frost(0.94));
                self.rect(x+j,y+j*7/5,1,1+tongue/2,frost(0.42));
            }
        }
        for (x,y,w) in [(44,28,2),(47,26,2),(53,23,2),(41,32,1),(67,18,3),(72,24,1)] {
            self.rect(x,y,w,1,frost(0.45));
        }
        self.ridge(&[(-16,55),(9,39),(18,34),(24,35),(30,31),(44,38),(53,36),
                     (67,39),(82,34),(88,35),(100,31),(110,36),(129,53)],blue(0.24));
        for (x,h) in [(15,7),(19,11),(24,6),(31,9),(35,5),(89,6),(96,9),(100,7),(108,10)] {
            self.tree(x,39,h,blue(0.36));
        }
        // Compress the massif into eighteen rows of water, breaking up
        // straight snow lines with a different horizontal drift on each wave.
        for (i,d) in [0,1,0,-1,-1,2,0,1,-2,0,3,-1,0,2,-2,1,-3,0].into_iter().enumerate() {
            let y=40+i as i32;
            let source=39-i as i32*2;
            for x in 14..108 {
                let sample=self.0[(source*self.1+x+d+(self.1-120)/2) as usize];
                let tint=if sample==0 {blue(0.44)} else {sample};
                let depth=blue(0.16+d as f32*0.026);
                self.rect(x,y,1,1,0xff000000|mix(depth,tint,0.64-i as f32*0.019));
            }
        }
        for (x,y,w) in [(35,40,18),(60,40,7),(73,40,14),(77,42,7),(79,43,3),
                        (74,45,6),(83,45,4),(77,47,5),(71,50,6),(80,52,4),
                        (50,44,8),(60,47,4),(40,49,6),(53,52,5),(66,55,7)] {
            self.rect(x,y,w,1,if (74..85).contains(&x) {frost(0.56)} else {blue(0.73)});
        }
        self.ridge(&[(-20,57),(-6,49),(5,45),(20,39),(28,44),(40,47),(45,53),(51,57)],blue(0.50));
        self.ridge(&[(81,57),(85,53),(87,51),(89,47),(104,41),(113,40),(131,52),(139,57)],blue(0.53));
        for (x,y,h) in [(-6,53,8),(1,50,11),(9,49,15),(16,47,24),(23,48,16),
                        (30,50,10),(37,53,7),(95,52,8),(102,47,15),(111,46,22),
                        (119,49,13),(125,52,11),(132,55,6)] {
            self.pine(x,y,h,blue(0.81),frost(0.54));
        }
        self.ridge(&[(-22,57),(-9,54),(1,48),(6,50),(20,45),(27,50),(35,50),
                     (42,54),(52,57)],blue(0.23));
        self.ridge(&[(81,57),(97,52),(102,48),(110,49),(117,45),(127,52),(141,57)],blue(0.23));
        for (x,y,w) in [(-7,54,4),(6,51,5),(23,49,4),(32,52,5),(96,54,4),(109,51,6),(119,49,3)] {
            self.rect(x,y,w,1,blue(0.63));
        }
    }

    fn amber(&mut self,t:&Theme) {
        let sand=|f| ink(mix(t.surface,t.pal.accent,f));
        let sun=|f| ink(mix(t.pal.accent,t.pal.text,f));
        self.ridge(&[(-20,57),(6,42),(19,35),(27,33),(35,27),(47,30),(55,37),
                     (69,35),(78,30),(85,26),(95,27),(99,32),(107,36),(122,44),(139,57)],sand(0.34));
        // Vertical fissures on the shady sides, narrow ledges facing the sun.
        self.ridge(&[(-15,55),(10,40),(21,33),(23,23),(30,23),(31,28),(34,28),
                     (37,15),(43,15),(45,27),(47,28),(49,34),(59,40)],sand(0.64));
        self.ridge(&[(3,49),(16,40),(24,35),(28,27),(29,34),(35,32),(38,20),
                     (40,30),(42,28),(46,36),(57,40)],sand(0.44));
        // The sun catches the stepped left face of the right-hand mesa.
        // Leave the cap and part of the slope visible above the cactus.
        self.ridge(&[(68,41),(76,34),(77,30),(80,28),(82,20),(88,20),
                     (90,28),(92,29),(93,25),(97,25),(99,35),(106,37),
                     (109,27),(114,27),(118,39),(129,49)],sand(0.65));
        self.ridge(&[(71,42),(79,35),(82,29),(84,27),(85,21),(87,29),
                     (88,24),(90,30),(94,33),(96,26),(99,35),(110,40)],sand(0.42));
        self.ridge(&[(72,42),(81,35),(85,32),(89,31),(94,35),(99,37)],sand(0.53));
        for (x,y,w,h) in [(37,15,7,1),(42,16,2,10),(44,27,2,4),(23,23,7,1),
                          (29,24,1,5),(46,31,2,4),(82,20,7,1),(82,21,2,5),
                          (81,25,2,3),(79,28,2,3),(77,31,2,2),(93,25,5,1),(93,26,1,4),(109,27,2,9)] {
            self.rect(x,y,w,h,sand(0.93));
        }
        self.ridge(&[(-20,57),(0,45),(11,43),(26,38),(33,38),(46,43),(59,40),
                     (70,41),(88,35),(94,38),(110,41),(121,45),(139,57)],sand(0.26));
        self.ridge(&[(-20,57),(-3,48),(14,43),(28,45),(40,49),(60,46),
                     (73,42),(86,43),(98,39),(110,40),(127,49),(139,57)],sand(0.75));
        for (x,y,h,dir) in [(-2,52,10,-1),(14,46,17,1),(24,46,10,-1),
                            (84,46,12,1),(101,43,26,-1),(114,46,15,1),(128,53,9,-1)] {
            let w=if h>19 {3} else {2};
            self.rect(x,y-h,w,h,sand(0.95));
            for side in [-1,1] {
                let reach=h/5;
                let bend=y-h*(if dir==side {5} else {3})/10;
                let stem=if side<0 {x-reach} else {x+w-1};
                self.rect(stem,bend,reach+1,w-1,sand(0.95));
                self.rect(x+side*reach,bend-h/4,w-1,h/4+1,sand(0.95));
            }
            self.rect(if x<60 {x+w-1} else {x},y-h,1,h/2,sun(0.51));
        }
        // The last glow of the sun runs down the dry wash.
        self.ridge(&[(-20,57),(-2,50),(14,46),(25,48),(48,51),(70,46),
                     (83,47),(101,43),(113,45),(131,54),(139,57)],sand(0.42));
        for (x,y,w) in [(56,44,11),(52,45,6),(61,48,9),(60,49,5),(48,51,14),
                        (54,52,14),(65,53,6),(55,55,16),(51,56,12)] {
            self.rect(x,y,w,1,sun(0.36));
        }
        self.ridge(&[(-22,57),(-4,54),(9,49),(23,51),(28,48),(33,49),(38,53),
                     (51,57),(68,57),(81,53),(87,49),(94,51),(107,46),(120,53),(141,57)],sand(0.19));
        for (x,y,w) in [(-6,55,6),(10,51,4),(23,54,8),(38,55,4),(83,54,6),(99,51,5),(112,52,6),(121,55,4)] {
            self.rect(x,y,w,1,sand(0.57));
        }
    }
}

mod iris;

#[cfg(test)]
#[test]
fn vistas_meet_the_frame_at_both_tips() {
    let (w,h)=super::forest::SIZE;
    for (i,t) in super::super::THEMES.iter().enumerate().take(4).skip(1) {
        let mut pixels=vec![0;(w*h) as usize];
        Art(&mut pixels,w).vista(i as u8+1,t);
        let sample=|x:i32,y:i32| pixels[(y*w+x+(w-120)/2) as usize];
        for x in [-21,140] {
            assert_eq!(sample(x,56),0);
            assert_ne!(sample(x,57),0);
        }
        assert!((-21..=140).all(|x| sample(x,57)!=0));
        assert!(pixels[..w as usize].iter().all(|&c| c==0));
    }
}
