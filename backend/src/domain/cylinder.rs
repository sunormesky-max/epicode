use super::tetra::TetraId;
use super::vertex::{Point3, VertexId};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CylinderLayer {
    Instinct,
    Relation,
    Cognitive,
    Service,
    Cycle,
    Identity,
}

impl CylinderLayer {
    pub fn all() -> &'static [CylinderLayer] {
        &[
            CylinderLayer::Instinct,
            CylinderLayer::Relation,
            CylinderLayer::Cognitive,
            CylinderLayer::Service,
            CylinderLayer::Cycle,
            CylinderLayer::Identity,
        ]
    }

    pub fn from_labels(labels: &[String]) -> CylinderLayer {
        let lower: Vec<String> = labels.iter().map(|l| l.to_lowercase()).collect();
        let lower_joined = lower.join(" ");

        if lower.iter().any(|l| l == "identity" || l == "system")
            || lower_joined.contains("identity")
        {
            return CylinderLayer::Identity;
        }
        if lower
            .iter()
            .any(|l| l == "cycle" || l == "loop" || l == "proactive" || l == "initiative")
            || lower_joined.contains("主动")
            || lower_joined.contains("循环")
        {
            return CylinderLayer::Cycle;
        }
        if lower.iter().any(|l| {
            l == "engineering"
                || l == "optimization"
                || l == "programming"
                || l == "database"
                || l == "storage"
                || l == "security"
                || l == "architecture"
        }) || lower_joined.contains("tool")
            || lower_joined.contains("service")
        {
            return CylinderLayer::Service;
        }
        if lower.iter().any(|l| {
            l == "ai"
                || l == "ml"
                || l == "science"
                || l == "biology"
                || l == "physics"
                || l == "mathematics"
                || l == "concept"
                || l == "reasoning"
        }) {
            return CylinderLayer::Cognitive;
        }
        if lower.iter().any(|l| {
            l == "relation"
                || l == "knowledge-graph"
                || l == "kg"
                || l == "concept"
                || l == "entity"
        }) || lower_joined.contains("关系")
            || lower_joined.contains("图谱")
            || lower_joined.contains("知识")
        {
            return CylinderLayer::Relation;
        }
        CylinderLayer::Instinct
    }

    pub fn index(self) -> usize {
        match self {
            CylinderLayer::Instinct => 0,
            CylinderLayer::Relation => 1,
            CylinderLayer::Cognitive => 2,
            CylinderLayer::Service => 3,
            CylinderLayer::Cycle => 4,
            CylinderLayer::Identity => 5,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            CylinderLayer::Instinct => "instinct",
            CylinderLayer::Relation => "relation",
            CylinderLayer::Cognitive => "cognitive",
            CylinderLayer::Service => "service",
            CylinderLayer::Cycle => "cycle",
            CylinderLayer::Identity => "identity",
        }
    }

    pub fn from_index(i: usize) -> Option<Self> {
        match i {
            0 => Some(CylinderLayer::Instinct),
            1 => Some(CylinderLayer::Relation),
            2 => Some(CylinderLayer::Cognitive),
            3 => Some(CylinderLayer::Service),
            4 => Some(CylinderLayer::Cycle),
            5 => Some(CylinderLayer::Identity),
            _ => None,
        }
    }

    pub fn has_ports(self) -> bool {
        self != CylinderLayer::Identity
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PortStatus {
    Free,
    Occupied,
    Broken,
}

#[derive(Debug, Clone)]
pub struct Port {
    pub id: VertexId,
    pub position: Point3,
    pub layer: CylinderLayer,
    pub connected_tetra: Option<TetraId>,
    pub status: PortStatus,
}

impl Port {
    pub fn new(id: VertexId, position: Point3, layer: CylinderLayer) -> Self {
        Self {
            id,
            position,
            layer,
            connected_tetra: None,
            status: PortStatus::Free,
        }
    }

    pub fn is_free(&self) -> bool {
        self.status == PortStatus::Free
    }

    pub fn assign(&mut self, tetra_id: TetraId) {
        self.connected_tetra = Some(tetra_id);
        self.status = PortStatus::Occupied;
    }

    pub fn release(&mut self) {
        self.connected_tetra = None;
        self.status = PortStatus::Free;
    }
}

#[derive(Debug, Clone)]
pub struct LayerZone {
    pub layer: CylinderLayer,
    pub z_min: f64,
    pub z_max: f64,
}

impl LayerZone {
    pub fn contains_z(&self, z: f64) -> bool {
        z >= self.z_min && z < self.z_max
    }

    pub fn center_z(&self) -> f64 {
        (self.z_min + self.z_max) / 2.0
    }

    pub fn height(&self) -> f64 {
        self.z_max - self.z_min
    }
}

/// 记忆空间的名字（仅作显示用；不拦截任何操作）。
#[derive(Debug, Clone)]
pub struct IdentityInfo {
    pub system_name: String,
}

const INITIAL_RADIUS: f64 = 2.0;
const INITIAL_HEIGHT: f64 = 12.0;
const PORTS_PER_RING: usize = 8;
const RING_SPACING: f64 = 1.0;

pub struct Cylinder {
    radius: f64,
    height: f64,
    zones: [LayerZone; 6],
    ports: Vec<Port>,
    next_vertex_id: VertexId,
    identity: Option<IdentityInfo>,
}

impl Default for Cylinder {
    fn default() -> Self {
        Self::new()
    }
}

impl Cylinder {
    pub fn new() -> Self {
        let layer_height = INITIAL_HEIGHT / 6.0;

        let zones = [
            LayerZone {
                layer: CylinderLayer::Instinct,
                z_min: 0.0,
                z_max: layer_height,
            },
            LayerZone {
                layer: CylinderLayer::Relation,
                z_min: layer_height,
                z_max: layer_height * 2.0,
            },
            LayerZone {
                layer: CylinderLayer::Cognitive,
                z_min: layer_height * 2.0,
                z_max: layer_height * 3.0,
            },
            LayerZone {
                layer: CylinderLayer::Service,
                z_min: layer_height * 3.0,
                z_max: layer_height * 4.0,
            },
            LayerZone {
                layer: CylinderLayer::Cycle,
                z_min: layer_height * 4.0,
                z_max: layer_height * 5.0,
            },
            LayerZone {
                layer: CylinderLayer::Identity,
                z_min: layer_height * 5.0,
                z_max: INITIAL_HEIGHT,
            },
        ];

        let mut cyl = Self {
            radius: INITIAL_RADIUS,
            height: INITIAL_HEIGHT,
            zones,
            ports: Vec::new(),
            next_vertex_id: 1_000_000,
            identity: None,
        };

        cyl.generate_initial_ports();
        cyl
    }

    fn generate_initial_ports(&mut self) {
        let ring_specs: Vec<(usize, f64)> = self
            .zones
            .iter()
            .enumerate()
            .filter(|(_, zone)| zone.layer.has_ports())
            .flat_map(|(zone_idx, zone)| {
                let num_rings = ((zone.height() / RING_SPACING).floor() as usize).max(1);
                (0..num_rings)
                    .map(move |ring| {
                        let z =
                            zone.z_min + (ring as f64 + 0.5) * (zone.height() / num_rings as f64);
                        (zone_idx, z)
                    })
                    .collect::<Vec<_>>()
            })
            .collect();

        for (zone_idx, z) in ring_specs {
            self.add_ring(zone_idx, z);
        }
    }

    fn add_ring(&mut self, zone_idx: usize, z: f64) {
        let layer = self.zones[zone_idx].layer;
        for i in 0..PORTS_PER_RING {
            let angle = (i as f64 / PORTS_PER_RING as f64) * std::f64::consts::TAU;
            let x = self.radius * angle.cos();
            let y = self.radius * angle.sin();
            let vid = self.next_vertex_id;
            self.next_vertex_id += 1;
            let pos = Point3::new(x, y, z);
            self.ports.push(Port::new(vid, pos, layer));
        }
    }

    pub fn zone_for_layer(&self, layer: CylinderLayer) -> &LayerZone {
        &self.zones[layer.index()]
    }

    /// 按纵坐标定位所在层区(六层平板之一); 不在任何层区时返回 None。
    pub fn zone_containing_z(&self, z: f64) -> Option<&LayerZone> {
        self.zones.iter().find(|zone| zone.contains_z(z))
    }

    pub fn find_free_port(&self, layer: CylinderLayer) -> Option<&Port> {
        self.ports.iter().find(|p| p.layer == layer && p.is_free())
    }

    pub fn find_free_port_mut(&mut self, layer: CylinderLayer) -> Option<&mut Port> {
        self.ports
            .iter_mut()
            .find(|p| p.layer == layer && p.is_free())
    }

    pub fn find_port_for_tetra(&self, tetra_id: TetraId) -> Option<&Port> {
        self.ports
            .iter()
            .find(|p| p.connected_tetra == Some(tetra_id))
    }

    pub fn assign_port(&mut self, layer: CylinderLayer, tetra_id: TetraId) -> Option<VertexId> {
        if let Some(port) = self.find_free_port_mut(layer) {
            let vid = port.id;
            port.assign(tetra_id);
            Some(vid)
        } else {
            None
        }
    }

    pub fn release_port(&mut self, tetra_id: TetraId) {
        if let Some(port) = self
            .ports
            .iter_mut()
            .find(|p| p.connected_tetra == Some(tetra_id))
        {
            port.release();
        }
    }

    /// Transfer one reserved Port only when its current owner is the expected one.
    /// Several in-flight placements can use the same sentinel owner, so looking up
    /// a Port by that owner alone is ambiguous.
    pub fn reassign_specific_port(
        &mut self,
        port_id: VertexId,
        expected_tetra_id: TetraId,
        new_tetra_id: TetraId,
    ) -> Result<(), String> {
        let port = self
            .ports
            .iter_mut()
            .find(|p| p.id == port_id)
            .ok_or_else(|| format!("port {} not found", port_id))?;
        if port.status != PortStatus::Occupied || port.connected_tetra != Some(expected_tetra_id) {
            return Err(format!(
                "port {} is not reserved by tetra {}",
                port_id, expected_tetra_id
            ));
        }
        port.assign(new_tetra_id);
        Ok(())
    }

    /// Release only the reservation for this exact Port and expected owner.
    pub fn release_specific_port(
        &mut self,
        port_id: VertexId,
        expected_tetra_id: TetraId,
    ) -> Result<(), String> {
        let port = self
            .ports
            .iter_mut()
            .find(|p| p.id == port_id)
            .ok_or_else(|| format!("port {} not found", port_id))?;
        if port.status != PortStatus::Occupied || port.connected_tetra != Some(expected_tetra_id) {
            return Err(format!(
                "port {} is not reserved by tetra {}",
                port_id, expected_tetra_id
            ));
        }
        port.release();
        Ok(())
    }

    pub fn assign_specific_port(
        &mut self,
        port_id: VertexId,
        tetra_id: TetraId,
    ) -> Result<(), String> {
        let port = self
            .ports
            .iter_mut()
            .find(|p| p.id == port_id)
            .ok_or_else(|| format!("port {} not found", port_id))?;
        if !port.is_free() {
            return Err(format!("port {} is not free", port_id));
        }
        port.assign(tetra_id);
        Ok(())
    }

    pub fn expand(&mut self) {
        let old_layer_height = self.height / 6.0;
        self.height += 6.0;
        let new_layer_height = self.height / 6.0;

        for zone in &mut self.zones {
            let idx = zone.layer.index();
            zone.z_min = idx as f64 * new_layer_height;
            zone.z_max = (idx as f64 + 1.0) * new_layer_height;
        }

        for port in &mut self.ports {
            let idx = port.layer.index();
            let old_base = idx as f64 * old_layer_height;
            let new_base = idx as f64 * new_layer_height;
            let t = if old_layer_height > 0.0 {
                (port.position.z - old_base) / old_layer_height
            } else {
                0.5
            };
            port.position.z = new_base + t * new_layer_height;
        }

        let layers_to_expand: Vec<(usize, f64)> = self
            .zones
            .iter()
            .enumerate()
            .filter(|(_, zone)| zone.layer.has_ports())
            .filter_map(|(zone_idx, zone)| {
                let top_ring_z = self
                    .ports
                    .iter()
                    .filter(|p| p.layer == zone.layer)
                    .map(|p| p.position.z)
                    .fold(0.0f64, f64::max);
                if zone.z_max - top_ring_z > RING_SPACING {
                    let z = top_ring_z + RING_SPACING;
                    if z < zone.z_max {
                        return Some((zone_idx, z));
                    }
                }
                None
            })
            .collect();

        for (zone_idx, z) in layers_to_expand {
            self.add_ring(zone_idx, z);
        }
    }

    pub fn ensure_free_port(&mut self, layer: CylinderLayer) -> Option<VertexId> {
        if self.find_free_port(layer).is_some() {
            return self
                .ports
                .iter()
                .find(|p| p.layer == layer && p.is_free())
                .map(|p| p.id);
        }

        let zone = &self.zones[layer.index()];
        let top_ring_z = self
            .ports
            .iter()
            .filter(|p| p.layer == layer)
            .map(|p| p.position.z)
            .fold(0.0f64, f64::max);

        if top_ring_z + RING_SPACING < zone.z_max {
            let z = top_ring_z + RING_SPACING;
            let zone_idx = layer.index();
            self.add_ring(zone_idx, z);
        } else {
            self.expand();
            if self.find_free_port(layer).is_none() {
                let zone = &self.zones[layer.index()];
                let z = (zone.z_min + zone.z_max) / 2.0;
                self.add_ring(layer.index(), z);
            }
        }

        self.find_free_port(layer).map(|p| p.id)
    }

    pub fn port_position(&self, port_id: VertexId) -> Option<Point3> {
        self.ports
            .iter()
            .find(|p| p.id == port_id)
            .map(|p| p.position)
    }

    pub fn all_ports(&self) -> &[Port] {
        &self.ports
    }

    pub fn identity(&self) -> Option<&IdentityInfo> {
        self.identity.as_ref()
    }

    /// 设置或覆盖记忆空间的名字。
    pub fn set_identity_name(&mut self, name: String) {
        self.identity = Some(IdentityInfo { system_name: name });
    }

    pub fn port_count(&self) -> usize {
        self.ports.len()
    }

    pub fn free_port_count(&self, layer: CylinderLayer) -> usize {
        self.ports
            .iter()
            .filter(|p| p.layer == layer && p.is_free())
            .count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cylinder_initial_ports() {
        let c = Cylinder::new();
        assert!(c.port_count() > 0, "cylinder should have initial ports");
        for layer in CylinderLayer::all() {
            if layer.has_ports() {
                assert!(
                    c.free_port_count(*layer) > 0,
                    "{:?} should have free ports",
                    layer
                );
            }
        }
    }

    #[test]
    fn identity_name_can_be_set_and_replaced() {
        let mut c = Cylinder::new();
        assert!(c.identity().is_none());
        c.set_identity_name("大卫".into());
        assert_eq!(c.identity().unwrap().system_name, "大卫");
        c.set_identity_name("改名".into());
        assert_eq!(c.identity().unwrap().system_name, "改名");
    }

    #[test]
    fn assign_and_release_port() {
        let mut c = Cylinder::new();
        let vid = c.assign_port(CylinderLayer::Instinct, 42);
        assert!(vid.is_some());
        let p = c.find_port_for_tetra(42).unwrap();
        assert_eq!(p.connected_tetra, Some(42));
        assert_eq!(p.status, PortStatus::Occupied);

        c.release_port(42);
        let p = c.find_port_for_tetra(42);
        assert!(p.is_none());
    }

    #[test]
    fn reserved_ports_transfer_and_release_by_exact_id() {
        let mut c = Cylinder::new();
        let first = c.assign_port(CylinderLayer::Instinct, u64::MAX).unwrap();
        let second = c.assign_port(CylinderLayer::Instinct, u64::MAX).unwrap();
        assert_ne!(first, second);

        assert!(c.reassign_specific_port(second, 7, 42).is_err());
        assert!(c.release_specific_port(second, 7).is_err());
        assert_eq!(c.find_port_for_tetra(u64::MAX).unwrap().id, first);

        c.reassign_specific_port(second, u64::MAX, 42).unwrap();
        assert_eq!(c.find_port_for_tetra(42).unwrap().id, second);
        assert!(c.release_specific_port(second, u64::MAX).is_err());
        assert_eq!(c.find_port_for_tetra(42).unwrap().id, second);

        c.release_specific_port(first, u64::MAX).unwrap();
        assert!(c
            .all_ports()
            .iter()
            .find(|p| p.id == first)
            .unwrap()
            .is_free());
        assert_eq!(c.find_port_for_tetra(42).unwrap().id, second);
    }

    #[test]
    fn expand_adds_ports() {
        let mut c = Cylinder::new();
        let before = c.port_count();
        let layer = CylinderLayer::Instinct;
        while c.free_port_count(layer) > 0 {
            c.assign_port(layer, 999);
        }
        c.ensure_free_port(layer);
        assert!(c.port_count() > before);
    }

    #[test]
    fn layer_zone_contains() {
        let c = Cylinder::new();
        let zone = c.zone_for_layer(CylinderLayer::Instinct);
        assert!(zone.contains_z(zone.center_z()));
        assert!(!zone.contains_z(-1.0));
    }

    #[test]
    fn layer_index_roundtrip() {
        for layer in CylinderLayer::all() {
            assert_eq!(CylinderLayer::from_index(layer.index()), Some(*layer));
        }
    }

    #[test]
    fn six_layer_structure() {
        let c = Cylinder::new();
        assert_eq!(c.zones.len(), 6, "should have 6 zones");

        let layer_height = 12.0 / 6.0;
        for (i, zone) in c.zones.iter().enumerate() {
            let expected_min = i as f64 * layer_height;
            let expected_max = (i as f64 + 1.0) * layer_height;
            assert!(
                (zone.z_min - expected_min).abs() < 1e-6,
                "zone {} z_min mismatch",
                i
            );
            assert!(
                (zone.z_max - expected_max).abs() < 1e-6,
                "zone {} z_max mismatch",
                i
            );
        }
    }

    #[test]
    fn identity_layer_has_no_ports() {
        let _c = Cylinder::new();
        assert!(
            !CylinderLayer::Identity.has_ports(),
            "Identity layer must not have ports"
        );
        for layer in CylinderLayer::all() {
            if *layer != CylinderLayer::Identity {
                assert!(layer.has_ports(), "{:?} should have ports", layer);
            }
        }
    }

    #[test]
    fn port_vertex_ids_start_at_one_million() {
        let c = Cylinder::new();
        for port in c.all_ports() {
            assert!(
                port.id >= 1_000_000,
                "port vid {} must be >= 1_000_000",
                port.id
            );
        }
    }

    #[test]
    fn from_labels_six_way() {
        assert_eq!(
            CylinderLayer::from_labels(&["identity".into()]),
            CylinderLayer::Identity
        );
        assert_eq!(
            CylinderLayer::from_labels(&["cycle".into()]),
            CylinderLayer::Cycle
        );
        assert_eq!(
            CylinderLayer::from_labels(&["engineering".into()]),
            CylinderLayer::Service
        );
        assert_eq!(
            CylinderLayer::from_labels(&["ai".into()]),
            CylinderLayer::Cognitive
        );
        assert_eq!(
            CylinderLayer::from_labels(&["knowledge-graph".into()]),
            CylinderLayer::Relation
        );
        assert_eq!(
            CylinderLayer::from_labels(&["random".into()]),
            CylinderLayer::Instinct
        );
    }
}
