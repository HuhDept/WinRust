//! Whose copy of the screen counts. A surface takes its own while there is no live glass, on a thread that may answer late:
//! at the sign-in such a copy came after ours. It counted as the newer one, so every paint showed the surface's own glass and
//! we put ours back right after it: the top bar flashed until something behind it changed.

use super::super::capture::SERIAL;
use super::*;

impl Surf {
    /// Whether our glass is the one to paint over for a surface whose own copy is `own`. If that is newer, ours is looked at
    /// again and leads from then on.
    pub(super) fn leads(&mut self, own: u64) -> bool {
        let Some(have) = self.glass.as_ref().map(|g| g.serial) else { return false };
        if have < own && self.beat != own {
            note("live glass is behind the surface's own");
            (self.beat, self.due) = (own, true);
        }
        have >= own
    }

    /// What is behind the surface was copied just now; `new`: it is another picture than before.
    pub(super) fn looked(&mut self, new: bool) {
        if !new && self.serial >= self.beat { return; }
        let was = std::mem::replace(&mut self.serial, SERIAL.fetch_add(1, Relaxed));
        // the same picture: the glass made of it is as new as this copy
        if !new && let Some(g) = &mut self.glass && g.serial == was { g.serial = self.serial; }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_late_copy_of_its_own_does_not_make_a_surface_flash() {
        let id = 0x7655;
        let s = super::super::tests::surf(id, Shown::Here);
        let mut s = s.lock().unwrap();
        assert!(!s.leads(0)); // no glass yet
        let ours = SERIAL.fetch_add(1, Relaxed);
        let own = SERIAL.fetch_add(1, Relaxed); // it came after ours
        s.serial = ours;
        s.glass = Some(Glass { serial: ours, px: vec![0; 800], spans: vec![] });
        // a paint a second, a look at what is behind after each, and nothing moves there
        let painted: Vec<bool> = (0..5).map(|_| {
            let led = s.leads(own);
            if std::mem::take(&mut s.due) { s.looked(false); }
            led
        }).collect();
        assert_eq!(painted, [false, true, true, true, true], "one change of glass, then it stays");
        assert_eq!(s.glass.as_ref().map(|g| g.serial), Some(s.serial)); // the GPU was not asked again
        let before = s.serial;
        s.looked(false);
        assert_eq!(s.serial, before); // nothing is shown anew for no reason
        s.looked(true);
        assert!(s.serial > before && s.glass.as_ref().is_some_and(|g| g.serial == before));
        drop(s);
        book().retain(|(h, _)| *h != id);
    }
}
