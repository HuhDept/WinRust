//! Caché LRU de sombras internas (Win11 Fluent 2 / ThemeShadow).

pub const MAX_SHADOW_CACHE_ENTRIES: usize = 32;

/// Niveles de elevación con su valor en DIP.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ElevationLevel {
    Layer1,
    Control2,
    Card8,
    Tooltip16,
    Flyout32,
    Dialog128,
}

impl ElevationLevel {
    pub const fn dip_elevation(self) -> i32 {
        match self {
            ElevationLevel::Layer1 => 1,
            ElevationLevel::Control2 => 2,
            ElevationLevel::Card8 => 8,
            ElevationLevel::Tooltip16 => 16,
            ElevationLevel::Flyout32 => 32,
            ElevationLevel::Dialog128 => 128,
        }
    }

    pub fn blur_and_offset(self) -> (f32, f32, f32) {
        match self {
            ElevationLevel::Layer1 => (1.0, 0.5, 0.08),
            ElevationLevel::Control2 => (2.0, 1.0, 0.10),
            ElevationLevel::Card8 => (8.0, 4.0, 0.16),
            ElevationLevel::Tooltip16 => (16.0, 8.0, 0.22),
            ElevationLevel::Flyout32 => (32.0, 12.0, 0.30),
            ElevationLevel::Dialog128 => (128.0, 24.0, 0.40),
        }
    }
}

/// Clave de caché de sombra.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ShadowKey {
    pub level: ElevationLevel,
    pub corner_radius_px: u16,
    pub dpi: u16,
    pub is_light: bool,
}

/// Modo de renderizado de sombra.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShadowRenderMode {
    CachedNineSlice,
    HighContrastBorder { width_dip: u8 },
    Disabled,
}

/// Selecciona el modo de renderizado según el contexto.
pub fn select_shadow_mode(enabled: bool, high_contrast: bool) -> ShadowRenderMode {
    if high_contrast {
        return ShadowRenderMode::HighContrastBorder { width_dip: 2 };
    }
    if !enabled {
        return ShadowRenderMode::Disabled;
    }
    ShadowRenderMode::CachedNineSlice
}

/// Nodo de la lista doblemente enlazada LRU.
struct LruNode<V> {
    key: ShadowKey,
    value: V,
    prev: Option<usize>,
    next: Option<usize>,
}

/// Caché LRU de capacidad fija (`<= MAX_SHADOW_CACHE_ENTRIES`).
pub struct ShadowLruCache<V> {
    nodes: Vec<Option<LruNode<V>>>,
    index: std::collections::HashMap<ShadowKey, usize>,
    head: Option<usize>, // más reciente
    tail: Option<usize>, // menos reciente
    cap: usize,
}

impl<V> ShadowLruCache<V> {
    pub fn new() -> Self {
        Self::with_capacity(MAX_SHADOW_CACHE_ENTRIES)
    }

    pub fn with_capacity(cap: usize) -> Self {
        Self {
            nodes: Vec::with_capacity(cap),
            index: std::collections::HashMap::with_capacity(cap),
            head: None,
            tail: None,
            cap,
        }
    }

    pub fn len(&self) -> usize {
        self.index.len()
    }

    pub fn is_empty(&self) -> bool {
        self.index.is_empty()
    }

    pub fn get(&mut self, k: &ShadowKey) -> Option<&V> {
        let &pos = self.index.get(k)?;
        self.promote(pos);
        self.nodes[pos].as_ref().map(|n| &n.value)
    }

    pub fn insert(&mut self, k: ShadowKey, v: V) {
        // Actualizar clave existente.
        if let Some(&pos) = self.index.get(&k) {
            if let Some(node) = self.nodes[pos].as_mut() {
                node.value = v;
            }
            self.promote(pos);
            return;
        }

        // Evict LRU si está lleno.
        if self.index.len() >= self.cap {
            if let Some(tail_pos) = self.tail {
                let tail_key = self.nodes[tail_pos].as_ref().unwrap().key;
                self.index.remove(&tail_key);
                self.detach(tail_pos);
                self.nodes[tail_pos] = None;
            }
        }

        let pos = match self.nodes.iter().position(|n| n.is_none()) {
            Some(free) => {
                self.nodes[free] = Some(LruNode {
                    key: k,
                    value: v,
                    prev: None,
                    next: self.head,
                });
                free
            }
            None => {
                let idx = self.nodes.len();
                self.nodes.push(Some(LruNode {
                    key: k,
                    value: v,
                    prev: None,
                    next: self.head,
                }));
                idx
            }
        };
        if let Some(head_pos) = self.head {
            if let Some(node) = self.nodes[head_pos].as_mut() {
                node.prev = Some(pos);
            }
        }
        self.head = Some(pos);
        if self.tail.is_none() {
            self.tail = Some(pos);
        }
        self.index.insert(k, pos);
    }

    pub fn invalidate_all(&mut self) {
        self.nodes.clear();
        self.index.clear();
        self.head = None;
        self.tail = None;
    }

    fn promote(&mut self, pos: usize) {
        if self.head == Some(pos) {
            return;
        }
        self.detach(pos);
        let node = self.nodes[pos].as_mut().unwrap();
        node.prev = None;
        node.next = self.head;
        if let Some(head_pos) = self.head {
            if let Some(head_node) = self.nodes[head_pos].as_mut() {
                head_node.prev = Some(pos);
            }
        }
        self.head = Some(pos);
        if self.tail.is_none() {
            self.tail = Some(pos);
        }
    }

    fn detach(&mut self, pos: usize) {
        let (prev, next) = {
            let node = self.nodes[pos].as_ref().unwrap();
            (node.prev, node.next)
        };
        if let Some(p) = prev {
            if let Some(n) = self.nodes[p].as_mut() {
                n.next = next;
            }
        } else {
            self.head = next;
        }
        if let Some(n) = next {
            if let Some(node) = self.nodes[n].as_mut() {
                node.prev = prev;
            }
        } else {
            self.tail = prev;
        }
    }
}

impl<V> Default for ShadowLruCache<V> {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lru_eviction_keeps_most_recent() {
        let mut cache: ShadowLruCache<u32> = ShadowLruCache::new();
        for i in 0..35u32 {
            let key = ShadowKey {
                level: ElevationLevel::Layer1,
                corner_radius_px: i as u16,
                dpi: 96,
                is_light: true,
            };
            cache.insert(key, i);
        }
        assert!(cache.len() <= MAX_SHADOW_CACHE_ENTRIES);
        // Las últimas insertadas deben estar presentes.
        assert!(cache.get(&ShadowKey {
            level: ElevationLevel::Layer1,
            corner_radius_px: 34,
            dpi: 96,
            is_light: true,
        }).is_some());
        // La primera insertada (esquina 0) debe haber sido evictada.
        assert!(cache.get(&ShadowKey {
            level: ElevationLevel::Layer1,
            corner_radius_px: 0,
            dpi: 96,
            is_light: true,
        }).is_none());
    }

    #[test]
    fn invalidate_all_empties_cache() {
        let mut cache: ShadowLruCache<u32> = ShadowLruCache::new();
        for i in 0..10u32 {
            cache.insert(
                ShadowKey {
                    level: ElevationLevel::Card8,
                    corner_radius_px: i as u16,
                    dpi: 96,
                    is_light: false,
                },
                i,
            );
        }
        assert_eq!(cache.len(), 10);
        cache.invalidate_all();
        assert_eq!(cache.len(), 0);
    }

    #[test]
    fn select_shadow_mode_high_contrast_border() {
        assert!(matches!(
            select_shadow_mode(true, true),
            ShadowRenderMode::HighContrastBorder { width_dip: 2 }
        ));
        assert!(matches!(
            select_shadow_mode(false, false),
            ShadowRenderMode::Disabled
        ));
        assert!(matches!(
            select_shadow_mode(true, false),
            ShadowRenderMode::CachedNineSlice
        ));
    }
}
