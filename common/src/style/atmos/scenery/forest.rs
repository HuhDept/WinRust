//! The Matrix Start landscape extends below the old 44-row sky and hills.
//! Coordinates keep the lake centred at x=60, with extra forest on either side.
use super::{Art, Theme, ink, mix};

pub(super) const SIZE:(i32,i32)=(164,58);

pub(super) fn fit(room:i32,regular:(i32,i32)) -> (i32,i32) {
    let (w,h)=SIZE;
    let width=(regular.1*w/44).min(room.max(regular.0));
    (width,(width*h+w-1)/w)
}

impl Art<'_> {
    pub(super) fn forest(&mut self,t:&Theme) {
        let green=|f| ink(mix(t.surface,t.pal.accent,f));
        let pine=ink(t.pal.accent);
        let rim=ink(mix(t.pal.accent,t.pal.text,0.36));
        self.rect(73,13,1,1,green(0.72));
        // Leave an open dip below the moon. A second, offset ridge
        // recedes between the low left bank and the high eastern pines.
        self.ridge(&[(-22,55),(9,37),(31,26),(45,31),(54,27),(61,30),
                     (76,22),(94,31),(104,27),(141,52)],green(0.17));
        self.ridge(&[(-22,55),(15,36),(29,30),(43,32),(62,36),
                     (82,27),(98,25),(115,35),(141,53)],green(0.31));
        for (x,y,h) in [(-7,49,10),(2,45,9),(8,40,8),(19,37,11),(34,36,12),
                        (42,36,8),(46,36,6),(52,36,5),(56,36,3),(66,36,5),
                        (69,35,7),(73,34,10),(80,34,13),(89,31,9),(105,35,14),
                        (111,36,13),(116,37,8),(123,42,12),(131,48,13)] {
            self.tree(x,y,h,green(if (51..69).contains(&x) {0.26} else {0.39}));
        }

        // Join the lower boughs, keeping the clearing darker than its banks.
        self.ridge(&[(-22,55),(-4,44),(15,36),(27,34),(42,35),(52,40),
                     (60,44),(77,34),(92,32),(108,34),(125,43),(141,51)],green(0.56));
        for (x,y,h) in [(-8,50,8),(3,47,14),(11,43,12),(20,39,13),(34,38,13),
                        (43,39,10),(48,38,7),(73,36,10),(77,37,15),(85,38,17),
                        (98,37,12),(108,40,19),(118,43,16),(129,48,12)] {
            self.tree(x,y,h,green(if x%2==0 {0.61} else {0.72}));
        }
        // Group the lit trees into silhouettes rather than evenly spaced bands.
        for (x,tip,base_y) in [(-4,40,51),(9,32,48),(16,25,44),(27,17,45),
                                (37,26,43),(44,31,42),(79,19,43),(91,7,46),
                                (102,15,44),(113,24,47),(123,34,49),(132,40,54)] {
            let base=if matches!(x,-4|9|44|113|123|132) {green(0.77)} else {pine};
            let edge=if matches!(x,27|79|91) {rim} else {base};
            self.pine(x,base_y,base_y-tip,base,edge);
        }
        self.undergrowth(t);
        self.lake(t);
        self.finish_banks(t);
        // Fireflies are single, still points in gaps between crowns. Bake
        // them into the same bitmap as the trees, well below star brightness.
        for (x,y,f) in [(6,36,0.28),(22,28,0.52),(42,36,0.43),
                        (74,31,0.54),(95,40,0.34),(109,26,0.44)] {
            self.rect(x,y,1,1,ink(mix(t.pal.accent,t.pal.text,f)));
        }
    }

    fn undergrowth(&mut self,t:&Theme) {
        let green=|f| ink(mix(t.surface,t.pal.accent,f));
        // Young trees close the spaces beneath the crowns down to the frame.
        for (x,y,h) in [(-13,56,10),(-1,53,11),(5,50,10),(13,48,9),(21,48,11),
                        (32,47,9),(40,47,11),(47,44,9),(51,40,6),(70,42,8),
                        (75,45,8),(84,47,9),(96,49,12),(108,49,11),(119,53,14),
                        (127,53,13),(136,55,9)] {
            self.tree(x,y,h,green(if (16..109).contains(&x) {0.83} else {0.60}));
        }
        self.ridge(&[(-22,57),(-6,50),(12,46),(26,48),(40,44),(54,48),
                     (60,52),(75,46),(90,49),(108,46),(124,50),(141,56)],green(0.42));
        for (x,y,h) in [(-14,60,10),(-6,59,15),(3,59,10),(8,56,13),(14,56,10),
                        (21,57,15),(27,56,10),(33,54,13),(39,53,10),(44,51,10),
                        (48,56,8),(70,56,11),(74,51,10),(82,55,15),(88,55,10),
                        (97,57,15),(104,57,11),(113,59,16),(121,60,12),(128,59,15),
                        (136,60,10)] {
            self.tree(x,y,h,green(if h>12 {0.57} else {0.32}));
        }
        // Overlap rounded tufts, tapering down to the outside of each bank.
        for (x,y,r) in [(-16,59,3),(-11,58,4),(-5,58,6),(2,57,5),(9,59,6),
                        (15,56,6),(21,58,5),(27,58,7),(34,57,5),(40,58,7),
                        (47,56,5),(52,59,5),(67,59,5),(72,57,5),(78,59,6),
                        (85,57,7),(91,56,5),(98,59,7),(104,57,5),(111,57,7),
                        (118,58,6),(124,58,5),(130,59,5),(136,59,3)] {
            self.disk(x,y,r,green(0.25));
            self.disk(x+1,y+2,r-1,green(0.19));
        }
    }

    // Finish each end with a small spruce and a descending grassy point.
    // The last four columns receive the shared premultiplied edge treatment.
    fn finish_banks(&mut self,t:&Theme) {
        let leaf=|f| ink(mix(t.surface,t.pal.accent,f));
        for (x,dir) in [(-22,1),(141,-1)] {
            for i in 0..14 {
                self.rect(x+i*dir,0,1,58,0);
            }
            let heights=if dir==1 {[0,1,1,2,2,3,5,4,5,6,6,7,8,8]}
                         else {[0,1,1,1,2,3,3,4,4,6,7,6,8,9]};
            for (i,h) in heights.into_iter().enumerate() {
                let col=x+dir*i as i32;
                self.rect(col,58-h,1,h,leaf(0.65));
                self.rect(col,59-h/2,1,h,leaf(0.32));
            }
            self.tree(x+dir*11,55,if dir==1 {11} else {14},leaf(0.74));
            self.tree(x+dir*7,56,6,leaf(0.48));
            self.disk(x+dir*13,57,4,leaf(0.34));
            self.disk(x+dir*9,58,3,leaf(0.25));
        }
    }

    fn lake(&mut self,t:&Theme) {
        let water=|f| ink(mix(t.surface,t.pal.text,f));
        let shade=|f| ink(mix(t.surface,t.pal.accent,f));
        // The glade opens behind a pair of wooded points. Nearer the viewer
        // the banks close in again, leaving a narrow dark strip at the frame.
        let banks=[(54,67),(52,69),(50,70),(47,68),(45,71),(48,74),
                   (51,73),(53,76),(50,79),(47,77),(43,75),(41,72),
                   (43,76),(46,78),(49,76),(47,73),(43,70),(41,72),
                   (45,75),(49,74),(51,72),(50,69),(52,67),(55,68)];
        // Reflect the actual canopy above the waterline. Displace successive
        // rows in short groups so the reflected branches break into ripples.
        let drift=[0,0,1,-1,-1,0,2,1,-1,0,0,2,-2,-1,1,1,0,-2,-1,2,0,1,-1,0];
        let stride=self.1;
        for (i,(left,right)) in banks.into_iter().enumerate() {
            let y=34+i as i32;
            let source_y=33-(i as i32*3/4);
            let near=i as f32/23.;
            for x in left..right {
                let dx=x-60+drift[i];
                let sx=60+dx*3/2+(stride-120)/2;
                let tree=self.0[(source_y*stride+sx) as usize];
                let depth=(x-left).min(right-1-x);
                let sky=water(0.38-0.18*near+0.026*drift[i] as f32);
                let green=((tree>>8)&255) as f32;
                let tint=if tree==0 {sky} else {shade(0.12+green/390.)};
                let mut color=if depth<2 {shade(0.18+0.04*depth as f32)}
                    else {0xff000000|mix(sky,tint,if tree==0 {0.0} else {0.74})};
                if matches!((y,x),(47,50..=54)|(52,62..=66)|(55,54..=57)) {
                    color=water(0.19);
                }
                self.rect(x,y,1,1,color);
            }
        }
        // Only a few broken strokes catch direct light under the crescent.
        for (x,y,w) in [(57,35,6),(55,38,4),(61,38,4),(58,40,6),
                        (55,42,4),(62,43,4),(57,45,6)] {
            self.rect(x,y,w,1,water(0.64));
        }
        for (x,y,w) in [(59,36,2),(58,39,4),(56,41,5),(62,41,2),(59,43,3)] {
            self.rect(x,y,w,1,water(1.0));
        }
        // Narrow secondary glints stay dimmer than the distant moon.
        for (x,y,w,f) in [(49,38,3,0.38),(68,41,4,0.41),(47,44,4,0.35),
                          (66,46,5,0.38),(54,47,3,0.46),(59,48,5,0.54),
                          (55,50,5,0.37),(63,51,3,0.42),(49,52,4,0.29),
                          (57,53,4,0.44),(62,55,3,0.33),(59,56,3,0.28)] {
            self.rect(x,y,w,1,water(f));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn moonlit_foliage_meets_the_lake_and_frame() {
        let (w,h)=SIZE;
        let mut canvas=vec![0;(w*h) as usize];
        Art(&mut canvas,w).draw(1,&super::super::super::THEMES[0],true);
        let px=|x:i32,y:i32| canvas[(y*w+x+(w-120)/2) as usize];
        let green=|x,y| (px(x,y)>>8)&255;
        assert!((54..69).all(|x|px(x,20)==0));
        // A low western crown and a high eastern one frame a dark valley.
        assert_eq!(px(27,16),0);
        assert!(green(28,19)>green(26,19));
        assert!(green(90,9)>green(92,9));
        assert!(green(60,31)<green(27,31) && green(60,31)<green(91,31));
        assert!(green(60,39)>green(60,38) && green(60,38)>green(60,57));
        assert_eq!(px(60,39),px(60,41));
        assert!((48..=57).all(|y|green(60,y)<green(60,40)));
        // The large pine is still broad where there used to be a bare trunk.
        assert!((89..=93).all(|x|green(x,42)>green(60,57)));
        for left in [0,102] {
            for y in 42..h {
                let mut row=(left..left+20).map(|x|px(x,y));
                let first=row.next().unwrap();
                assert!(row.any(|color|color!=first),"empty bank at {left}, {y}");
            }
        }
        assert!((33..h).all(|y|px(60,y)!=0));
        assert_ne!(px(60,h-1),px(10,h-1));
        assert_ne!(px(60,57),px(53,57));
        assert_ne!(px(60,57),px(70,57));
        for x in [-21,140] {
            assert_eq!(px(x,56),0);
            assert_ne!(px(x,57),0);
        }
        let tones:std::collections::BTreeSet<_>=(46..56).flat_map(|y|(55..67).map(move |x|px(x,y))).collect();
        assert!(tones.len()>=10);
    }

    #[test]
    fn forest_fits_both_long_names_and_the_full_footer() {
        assert_eq!(fit(287,(159,58)),(216,77));
        assert_eq!(fit(180,(159,58)),(180,64));
        assert_eq!(fit(100,(159,58)),(159,57));
    }
}
