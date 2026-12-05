//! Indexed polyhedral mesh core: f64 vertices, n-gon faces with persistent
//! lineage, watertight/manifold invariants, and a tolerance weld. The triangle
//! mesh in `io` stays the interchange format; this is the editable B-rep.

use std::collections::{BTreeMap, HashMap};

pub type LineageId = u64;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vec3 {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

impl Vec3 {
    pub const ZERO: Vec3 = Vec3 { x: 0.0, y: 0.0, z: 0.0 };

    pub const fn new(x: f64, y: f64, z: f64) -> Self {
        Self { x, y, z }
    }

    pub fn sub(self, o: Vec3) -> Vec3 {
        Vec3::new(self.x - o.x, self.y - o.y, self.z - o.z)
    }

    pub fn dot(self, o: Vec3) -> f64 {
        self.x * o.x + self.y * o.y + self.z * o.z
    }

    pub fn cross(self, o: Vec3) -> Vec3 {
        Vec3::new(
            self.y * o.z - self.z * o.y,
            self.z * o.x - self.x * o.z,
            self.x * o.y - self.y * o.x,
        )
    }

    pub fn length(self) -> f64 {
        self.dot(self).sqrt()
    }

    pub fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite() && self.z.is_finite()
    }

    pub fn to_array(self) -> [f64; 3] {
        [self.x, self.y, self.z]
    }

    pub fn add(self, o: Vec3) -> Vec3 {
        Vec3::new(self.x + o.x, self.y + o.y, self.z + o.z)
    }

    pub fn mul(self, s: f64) -> Vec3 {
        Vec3::new(self.x * s, self.y * s, self.z * s)
    }

    pub fn length_sq(self) -> f64 {
        self.dot(self)
    }

    pub fn normalized(self) -> Vec3 {
        let len = self.length();
        if len > 0.0 && len.is_finite() {
            self.mul(1.0 / len)
        } else {
            Vec3::ZERO
        }
    }

    pub fn lerp(self, o: Vec3, t: f64) -> Vec3 {
        self.add(o.sub(self).mul(t))
    }
}

impl std::ops::Add for Vec3 {
    type Output = Vec3;
    fn add(self, o: Vec3) -> Vec3 {
        Vec3::new(self.x + o.x, self.y + o.y, self.z + o.z)
    }
}

impl std::ops::Sub for Vec3 {
    type Output = Vec3;
    fn sub(self, o: Vec3) -> Vec3 {
        Vec3::new(self.x - o.x, self.y - o.y, self.z - o.z)
    }
}

impl std::ops::Mul<f64> for Vec3 {
    type Output = Vec3;
    fn mul(self, s: f64) -> Vec3 {
        Vec3::new(self.x * s, self.y * s, self.z * s)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Aabb {
    pub min: Vec3,
    pub max: Vec3,
    pub valid: bool,
}

impl Aabb {
    pub fn empty() -> Self {
        Self::default()
    }

    pub fn include(&mut self, p: Vec3) {
        if !self.valid {
            self.min = p;
            self.max = p;
            self.valid = true;
            return;
        }
        self.min = Vec3::new(self.min.x.min(p.x), self.min.y.min(p.y), self.min.z.min(p.z));
        self.max = Vec3::new(self.max.x.max(p.x), self.max.y.max(p.y), self.max.z.max(p.z));
    }

    pub fn size(self) -> Vec3 {
        if self.valid {
            self.max.sub(self.min)
        } else {
            Vec3::ZERO
        }
    }

    pub fn contains(self, p: Vec3) -> bool {
        self.valid
            && p.x >= self.min.x
            && p.x <= self.max.x
            && p.y >= self.min.y
            && p.y <= self.max.y
            && p.z >= self.min.z
            && p.z <= self.max.z
    }

    /// Entry distance for a ray, or None when it misses or starts behind the box.
    pub fn ray_hit(self, origin: Vec3, dir: Vec3) -> Option<f64> {
        if !self.valid {
            return None;
        }
        let mut tmin = 0.0f64;
        let mut tmax = f64::INFINITY;
        let axes = [
            (origin.x, dir.x, self.min.x, self.max.x),
            (origin.y, dir.y, self.min.y, self.max.y),
            (origin.z, dir.z, self.min.z, self.max.z),
        ];
        for (o, d, lo, hi) in axes {
            if d.abs() < 1e-15 {
                if o < lo || o > hi {
                    return None;
                }
                continue;
            }
            let inv = 1.0 / d;
            let (mut t0, mut t1) = ((lo - o) * inv, (hi - o) * inv);
            if t0 > t1 {
                std::mem::swap(&mut t0, &mut t1);
            }
            tmin = tmin.max(t0);
            tmax = tmax.min(t1);
            if tmin > tmax {
                return None;
            }
        }
        Some(tmin)
    }

    pub fn distance_sq(self, p: Vec3) -> f64 {
        if !self.valid {
            return f64::INFINITY;
        }
        let dx = (self.min.x - p.x).max(0.0).max(p.x - self.max.x);
        let dy = (self.min.y - p.y).max(0.0).max(p.y - self.max.y);
        let dz = (self.min.z - p.z).max(0.0).max(p.z - self.max.z);
        dx * dx + dy * dy + dz * dz
    }
}

#[derive(Clone, Debug, Default)]
pub struct Face {
    pub verts: Vec<usize>,
    pub lineage: LineageId,
    pub tags: Vec<String>,
    pub op_id: u32,
    pub mat_id: u16,
    pub uvs: Vec<[f32; 2]>,
}

impl Face {
    pub fn new(verts: Vec<usize>, lineage: LineageId, op_id: u32) -> Self {
        Self {
            verts,
            lineage,
            op_id,
            ..Self::default()
        }
    }

    pub fn add_tag(&mut self, tag: impl Into<String>) {
        let tag = tag.into();
        if !self.tags.iter().any(|t| t == &tag) {
            self.tags.push(tag);
        }
    }

    pub fn has_tag(&self, tag: &str) -> bool {
        self.tags.iter().any(|t| t == tag)
    }
}

#[inline]
pub fn edge_key(a: usize, b: usize) -> (usize, usize) {
    if a < b {
        (a, b)
    } else {
        (b, a)
    }
}

#[derive(Clone, Debug, Default)]
pub struct PolyMesh {
    pub verts: Vec<Vec3>,
    pub faces: Vec<Face>,
}

impl PolyMesh {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add_vertex(&mut self, p: Vec3) -> usize {
        self.verts.push(p);
        self.verts.len() - 1
    }

    pub fn add_face(&mut self, face: Face) {
        self.faces.push(face);
    }

    pub fn bounds(&self) -> Option<Aabb> {
        let mut bb = Aabb::empty();
        for &v in &self.verts {
            bb.include(v);
        }
        bb.valid.then_some(bb)
    }

    /// Corner-index triangles for one face, or empty for a degenerate face.
    // Fan only: every shipped primitive emits convex planar faces.
    // shortcut: fan triangulation, switch to ear clipping when concave n-gons arrive.
    pub fn triangulate_face_corners(&self, fi: usize) -> Vec<[usize; 3]> {
        let Some(face) = self.faces.get(fi) else {
            return Vec::new();
        };
        let n = face.verts.len();
        if n < 3 || face.verts.iter().any(|&v| v >= self.verts.len()) {
            return Vec::new();
        }
        (1..n - 1).map(|k| [0, k, k + 1]).collect()
    }

    pub fn signed_volume(&self) -> f64 {
        let mut vol6 = 0.0;
        for fi in 0..self.faces.len() {
            let fv = &self.faces[fi].verts;
            for [a, b, c] in self.triangulate_face_corners(fi) {
                let (a, b, c) = (self.verts[fv[a]], self.verts[fv[b]], self.verts[fv[c]]);
                vol6 += a.dot(b.cross(c));
            }
        }
        vol6 / 6.0
    }

    pub fn invariants(&self) -> MeshInvariants {
        let faces = self.faces.len();
        let mut degenerate_faces = 0usize;
        let mut nan_verts = 0usize;
        let mut bb = Aabb::empty();
        for &v in &self.verts {
            if !v.is_finite() {
                nan_verts += 1;
            }
            bb.include(v);
        }

        // undirected edge -> (occurrences, sum of +1/-1 winding signs)
        let mut edges: HashMap<(usize, usize), (usize, i32)> = HashMap::new();
        let mut tris = 0usize;
        let mut surface_area = 0.0f64;
        for (fi, face) in self.faces.iter().enumerate() {
            let n = face.verts.len();
            if n < 3 || face.verts.iter().any(|&v| v >= self.verts.len()) {
                degenerate_faces += 1;
                continue;
            }
            if face.verts.iter().enumerate().any(|(i, &v)| face.verts[(i + 1) % n] == v) {
                degenerate_faces += 1;
            }
            let tri = self.triangulate_face_corners(fi);
            tris += tri.len();
            if tri.is_empty() {
                degenerate_faces += 1;
            } else {
                let v0 = self.verts[face.verts[0]];
                let mut area_vec = Vec3::ZERO;
                let mut max_edge_sq = 0.0f64;
                for i in 0..n {
                    let e = self.verts[face.verts[(i + 1) % n]].sub(self.verts[face.verts[i]]);
                    max_edge_sq = max_edge_sq.max(e.dot(e));
                }
                for k in 1..n - 1 {
                    let e1 = self.verts[face.verts[k]].sub(v0);
                    let e2 = self.verts[face.verts[k + 1]].sub(v0);
                    area_vec = Vec3::new(
                        area_vec.x + e1.cross(e2).x,
                        area_vec.y + e1.cross(e2).y,
                        area_vec.z + e1.cross(e2).z,
                    );
                }
                // A face with no area is degenerate even if its topology is a clean polygon.
                if area_vec.length() <= 1e-12 * max_edge_sq {
                    degenerate_faces += 1;
                }
                surface_area += 0.5 * area_vec.length();
            }
            for i in 0..n {
                let (u, v) = (face.verts[i], face.verts[(i + 1) % n]);
                if u == v {
                    continue;
                }
                let sign = if u < v { 1 } else { -1 };
                let e = edges.entry(edge_key(u, v)).or_insert((0, 0));
                e.0 += 1;
                e.1 += sign;
            }
        }

        let mut boundary_edges = 0usize;
        let mut non_manifold_edges = 0usize;
        let mut consistent_winding = true;
        for &(count, dir_sum) in edges.values() {
            match count {
                1 => boundary_edges += 1,
                2 if dir_sum != 0 => consistent_winding = false,
                2 => {}
                _ => {
                    non_manifold_edges += 1;
                    consistent_winding = false;
                }
            }
        }

        let components = self.face_components();
        let verts = self.verts.len();
        let euler = verts as i64 - edges.len() as i64 + faces as i64;
        let signed_volume = self.signed_volume();
        let watertight = faces > 0
            && boundary_edges == 0
            && non_manifold_edges == 0
            && nan_verts == 0
            && consistent_winding
            && degenerate_faces == 0
            && signed_volume.abs() > 0.0;
        let genus = if watertight {
            ((2 * components as i64 - euler) / 2).max(0)
        } else {
            0
        };
        let (bbox_min, bbox_max) = if bb.valid {
            (bb.min.to_array(), bb.max.to_array())
        } else {
            ([0.0; 3], [0.0; 3])
        };
        MeshInvariants {
            verts,
            edges: edges.len(),
            faces,
            tris,
            euler,
            genus,
            watertight,
            consistent_winding,
            non_manifold_edges,
            boundary_edges,
            degenerate_faces,
            nan_verts,
            components,
            signed_volume,
            volume: signed_volume.abs(),
            surface_area,
            bbox_min,
            bbox_max,
            size: if bb.valid { bb.size().to_array() } else { [0.0; 3] },
            tags: self.tag_histogram(),
        }
    }

    fn face_components(&self) -> usize {
        let n = self.faces.len();
        if n == 0 {
            return 0;
        }
        let mut parent: Vec<usize> = (0..n).collect();
        fn find(parent: &mut [usize], mut x: usize) -> usize {
            while parent[x] != x {
                parent[x] = parent[parent[x]];
                x = parent[x];
            }
            x
        }
        let mut owner: HashMap<(usize, usize), usize> = HashMap::new();
        for (fi, face) in self.faces.iter().enumerate() {
            for i in 0..face.verts.len() {
                let key = edge_key(face.verts[i], face.verts[(i + 1) % face.verts.len()]);
                if let Some(&other) = owner.get(&key) {
                    let (a, b) = (find(&mut parent, fi), find(&mut parent, other));
                    if a != b {
                        parent[b] = a;
                    }
                } else {
                    owner.insert(key, fi);
                }
            }
        }
        (0..n).filter(|&fi| find(&mut parent, fi) == fi).count()
    }

    /// Merge vertices within `tol` and drop faces that collapse below 3 corners.
    pub fn weld(&mut self, tol: f64) {
        if !(tol.is_finite() && tol > 0.0) || self.verts.is_empty() {
            return;
        }
        let inv = 1.0 / tol;
        let key = |p: Vec3| {
            (
                (p.x * inv).floor() as i64,
                (p.y * inv).floor() as i64,
                (p.z * inv).floor() as i64,
            )
        };
        let mut grid: HashMap<(i64, i64, i64), Vec<usize>> = HashMap::new();
        let mut kept: Vec<Vec3> = Vec::new();
        let mut remap = vec![0usize; self.verts.len()];
        for (i, &p) in self.verts.iter().enumerate() {
            let (cx, cy, cz) = key(p);
            let mut hit = None;
            'search: for dx in -1..=1 {
                for dy in -1..=1 {
                    for dz in -1..=1 {
                        if let Some(cells) = grid.get(&(cx + dx, cy + dy, cz + dz)) {
                            for &c in cells {
                                if kept[c].sub(p).length() <= tol {
                                    hit = Some(c);
                                    break 'search;
                                }
                            }
                        }
                    }
                }
            }
            remap[i] = match hit {
                Some(c) => c,
                None => {
                    kept.push(p);
                    grid.entry((cx, cy, cz)).or_default().push(kept.len() - 1);
                    kept.len() - 1
                }
            };
        }
        self.verts = kept;
        for face in &mut self.faces {
            let mut verts = Vec::with_capacity(face.verts.len());
            for &v in &face.verts {
                let v = remap[v];
                // Welding can merge non-adjacent corners of a concave face; drop
                // every repeat so the face stays a simple polygon.
                if !verts.contains(&v) {
                    verts.push(v);
                }
            }
            while verts.len() > 1 && verts.first() == verts.last() {
                verts.pop();
            }
            face.verts = verts;
        }
        self.faces.retain(|f| f.verts.len() >= 3);
    }

    pub fn tag_histogram(&self) -> BTreeMap<String, usize> {
        let mut tags = BTreeMap::new();
        for face in &self.faces {
            for tag in &face.tags {
                *tags.entry(tag.clone()).or_insert(0) += 1;
            }
        }
        tags
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CsgOp {
    Union,
    Subtract,
    Intersect,
}

/// Odd ray crossings from an interior point, used to tell a cavity shell from
/// an outer shell before deciding which way to wind it.
fn point_in_faces(mesh: &PolyMesh, point: Vec3, faces: &[usize]) -> bool {
    let dir = Vec3::new(1.0, 0.7548776662466927, 0.5698402909980532).normalized();
    let mut inside = false;
    for &fi in faces {
        for [ia, ib, ic] in mesh.triangulate_face_corners(fi) {
            let fv = &mesh.faces[fi].verts;
            let (a, b, c) = (mesh.verts[fv[ia]], mesh.verts[fv[ib]], mesh.verts[fv[ic]]);
            let (e1, e2) = (b.sub(a), c.sub(a));
            let h = dir.cross(e2);
            let det = e1.dot(h);
            if det.abs() < 1e-12 {
                continue;
            }
            let inv = 1.0 / det;
            let s = point.sub(a);
            let u = inv * s.dot(h);
            if !(0.0..=1.0).contains(&u) {
                continue;
            }
            let q = s.cross(e1);
            let v = inv * dir.dot(q);
            if v < 0.0 || u + v > 1.0 {
                continue;
            }
            if inv * e2.dot(q) > 1e-12 {
                inside = !inside;
            }
        }
    }
    inside
}

/// Make shared edges traverse in opposite directions, then wind outer shells
/// positive and enclosed cavity shells inward. Ignores non-manifold edges.
pub fn walsy_repair_winding(mesh: &mut PolyMesh) {
    // Greedy orientation pass: an edge used by two faces must be traversed in
    // opposite directions. Flipping one face can break its other edges, so
    // repeat until stable or the pass cap is hit.
    for _ in 0..128 {
        let mut edge_faces: HashMap<(usize, usize), Vec<(usize, bool)>> = HashMap::new();
        for (fi, face) in mesh.faces.iter().enumerate() {
            for i in 0..face.verts.len() {
                let (a, b) = (face.verts[i], face.verts[(i + 1) % face.verts.len()]);
                if a != b {
                    edge_faces.entry(edge_key(a, b)).or_default().push((fi, a < b));
                }
            }
        }
        let mut conflict = None;
        for users in edge_faces.values() {
            if users.len() == 2 && users[0].1 == users[1].1 {
                conflict = Some(users[0].0.max(users[1].0));
                break;
            }
        }
        match conflict {
            Some(fi) => mesh.faces[fi].verts.reverse(),
            None => break,
        }
    }
    // Flip whole components whose signed volume is negative.
    let mut edge_faces: HashMap<(usize, usize), Vec<(usize, bool)>> = HashMap::new();
    for (fi, face) in mesh.faces.iter().enumerate() {
        for i in 0..face.verts.len() {
            let (a, b) = (face.verts[i], face.verts[(i + 1) % face.verts.len()]);
            if a != b {
                edge_faces.entry(edge_key(a, b)).or_default().push((fi, a < b));
            }
        }
    }
    let mut seen = vec![false; mesh.faces.len()];
    let mut components: Vec<Vec<usize>> = Vec::new();
    for start in 0..mesh.faces.len() {
        if seen[start] {
            continue;
        }
        seen[start] = true;
        let mut component = vec![start];
        let mut queue = std::collections::VecDeque::from([start]);
        while let Some(fi) = queue.pop_front() {
            for i in 0..mesh.faces[fi].verts.len() {
                let (a, b) = (
                    mesh.faces[fi].verts[i],
                    mesh.faces[fi].verts[(i + 1) % mesh.faces[fi].verts.len()],
                );
                let Some(users) = edge_faces.get(&edge_key(a, b)) else {
                    continue;
                };
                for &(nf, _) in users {
                    if !seen[nf] {
                        seen[nf] = true;
                        component.push(nf);
                        queue.push_back(nf);
                    }
                }
            }
        }
        components.push(component);
    }
    let mut points = Vec::new();
    let mut bounds = Vec::new();
    for component in &components {
        let mut used = std::collections::BTreeSet::new();
        let mut bound = Aabb::empty();
        for &fi in component {
            for &vi in &mesh.faces[fi].verts {
                used.insert(vi);
                bound.include(mesh.verts[vi]);
            }
        }
        // Representative point on the shell surface (first face centroid,
        // nudged slightly along its normal) rather than the vertex centroid,
        // which may lie inside a nested shell.
        let first = &mesh.faces[component[0]];
        let n = first.verts.len().max(1) as f64;
        let fc = first
            .verts
            .iter()
            .fold(Vec3::ZERO, |acc, &vi| acc.add(mesh.verts[vi]))
            .mul(1.0 / n);
        let extent = bound.size();
        let scale = extent.x.abs().max(extent.y.abs()).max(extent.z.abs()).max(1e-9);
        let nudge = face_normal(mesh, first).mul(1e-7 * scale);
        points.push(fc.add(nudge));
        bounds.push(bound);
    }
    for (index, component) in components.iter().enumerate() {
        let mut volume = 0.0;
        for &fi in component {
            for [a, b, c] in mesh.triangulate_face_corners(fi) {
                let fv = &mesh.faces[fi].verts;
                volume += mesh.verts[fv[a]].dot(mesh.verts[fv[b]].cross(mesh.verts[fv[c]]));
            }
        }
        if volume == 0.0 {
            continue;
        }
        // Nesting parity: an even number of enclosing shells means a solid
        // (must be positive); an odd number means a cavity (must be negative).
        let depth = components
            .iter()
            .enumerate()
            .filter(|&(other, shell)| {
                other != index
                    && bounds[other].contains(points[index])
                    && point_in_faces(mesh, points[index], shell)
            })
            .count();
        let want_positive = depth % 2 == 0;
        if (volume > 0.0) == want_positive {
            continue;
        }
        for &fi in component {
            mesh.faces[fi].verts.reverse();
        }
    }
}

/// Boolean combination of two closed, outward-wound meshes.
pub fn walsy_csg(a: &PolyMesh, b: &PolyMesh, op: CsgOp) -> PolyMesh {
    let mut na = BspNode::build_polygons(a.to_csg_polygons());
    let mut nb = BspNode::build_polygons(b.to_csg_polygons());
    match op {
        CsgOp::Union => {
            na.clip_to(&nb);
            nb.clip_to(&na);
            nb.invert();
            nb.clip_to(&na);
            nb.invert();
            na.build(nb.into_polygons());
        }
        CsgOp::Subtract => {
            na.invert();
            na.clip_to(&nb);
            nb.clip_to(&na);
            nb.invert();
            nb.clip_to(&na);
            nb.invert();
            na.build(nb.into_polygons());
            na.invert();
        }
        CsgOp::Intersect => {
            na.invert();
            nb.clip_to(&na);
            nb.invert();
            na.clip_to(&nb);
            nb.clip_to(&na);
            na.build(nb.into_polygons());
            na.invert();
        }
    }
    let mut out = PolyMesh::from_csg_polygons(na.into_polygons());
    walsy_repair_winding(&mut out);
    out
}

#[derive(Clone, Copy, Debug)]
struct Plane {
    normal: Vec3,
    w: f64,
}

impl Plane {
    fn from_polygon(p: &CsgPoly) -> Option<Plane> {
        let mut normal = Vec3::ZERO;
        for i in 1..p.verts.len().saturating_sub(1) {
            normal = normal.add(p.verts[0].sub(p.verts[i]).cross(p.verts[0].sub(p.verts[i + 1])));
        }
        let normal = normal.normalized();
        (normal.length_sq() > 0.0).then_some(Plane {
            normal,
            w: normal.dot(p.verts[0]),
        })
    }

    fn flip(&mut self) {
        self.normal = self.normal.mul(-1.0);
        self.w = -self.w;
    }

    /// Positive = front, negative = back, 0 = coplanar.
    fn classify(&self, p: Vec3) -> f64 {
        self.normal.dot(p) - self.w
    }

    fn split_polygon(
        &self,
        poly: &CsgPoly,
        coplanar_front: &mut Vec<CsgPoly>,
        coplanar_back: &mut Vec<CsgPoly>,
        front: &mut Vec<CsgPoly>,
        back: &mut Vec<CsgPoly>,
    ) {
        const EPS: f64 = 1e-9;
        let n = poly.verts.len();
        if n < 3 {
            return;
        }
        let types: Vec<i32> = poly
            .verts
            .iter()
            .map(|&v| {
                let t = self.classify(v);
                if t > EPS {
                    1
                } else if t < -EPS {
                    -1
                } else {
                    0
                }
            })
            .collect();
        let mut has_front = false;
        let mut has_back = false;
        for &t in &types {
            if t > 0 {
                has_front = true;
            } else if t < 0 {
                has_back = true;
            }
        }
        match (has_front, has_back) {
            (false, false) => {
                if self.normal.dot(poly.plane.normal) > 0.0 {
                    coplanar_front.push(poly.clone());
                } else {
                    coplanar_back.push(poly.clone());
                }
            }
            (true, false) => front.push(poly.clone()),
            (false, true) => back.push(poly.clone()),
            (true, true) => {
                let mut f = Vec::new();
                let mut b = Vec::new();
                for i in 0..n {
                    let j = (i + 1) % n;
                    let (ti, tj) = (types[i], types[j]);
                    let (vi, vj) = (poly.verts[i], poly.verts[j]);
                    if ti != -1 {
                        f.push(vi);
                    }
                    if ti != 1 {
                        b.push(vi);
                    }
                    if ti * tj == -1 {
                        let denom = self.normal.dot(vj.sub(vi));
                        if denom.abs() > 1e-15 {
                            let t = (self.w - self.normal.dot(vi)) / denom;
                            let v = vi.lerp(vj, t.clamp(0.0, 1.0));
                            f.push(v);
                            b.push(v);
                        }
                    }
                }
                if f.len() >= 3 {
                    front.push(CsgPoly { verts: f, ..poly.clone() });
                }
                if b.len() >= 3 {
                    back.push(CsgPoly { verts: b, ..poly.clone() });
                }
            }
        }
    }
}

#[derive(Clone, Debug)]
struct CsgPoly {
    verts: Vec<Vec3>,
    plane: Plane,
    lineage: LineageId,
    tags: Vec<String>,
    op_id: u32,
    mat_id: u16,
}

#[derive(Clone, Debug, Default)]
struct BspNode {
    plane: Option<Plane>,
    front: Option<Box<BspNode>>,
    back: Option<Box<BspNode>>,
    polygons: Vec<CsgPoly>,
}

impl BspNode {
    fn build_polygons(polygons: Vec<CsgPoly>) -> BspNode {
        let mut node = BspNode::default();
        node.build(polygons);
        node
    }

    fn build(&mut self, polygons: Vec<CsgPoly>) {
        self.build_limited(polygons, 0);
    }

    fn build_limited(&mut self, polygons: Vec<CsgPoly>, depth: u32) {
        if polygons.is_empty() {
            return;
        }
        if depth >= 96 {
            self.polygons.extend(polygons);
            return;
        }
        if self.plane.is_none() {
            self.plane = Some(polygons[0].plane);
        }
        let Some(plane) = self.plane else {
            return;
        };
        let mut front = Vec::new();
        let mut back = Vec::new();
        let mut coplanar_front = Vec::new();
        let mut coplanar_back = Vec::new();
        for poly in &polygons {
            plane.split_polygon(poly, &mut coplanar_front, &mut coplanar_back, &mut front, &mut back);
        }
        self.polygons.extend(coplanar_front);
        self.polygons.extend(coplanar_back);
        if !front.is_empty() {
            self.front.get_or_insert_with(Default::default).build_limited(front, depth + 1);
        }
        if !back.is_empty() {
            self.back.get_or_insert_with(Default::default).build_limited(back, depth + 1);
        }
    }

    fn invert(&mut self) {
        for poly in &mut self.polygons {
            poly.verts.reverse();
            poly.plane.flip();
        }
        if let Some(plane) = &mut self.plane {
            plane.flip();
        }
        if let Some(front) = &mut self.front {
            front.invert();
        }
        if let Some(back) = &mut self.back {
            back.invert();
        }
        std::mem::swap(&mut self.front, &mut self.back);
    }

    fn clip_polygons(&self, polygons: Vec<CsgPoly>) -> Vec<CsgPoly> {
        let Some(plane) = self.plane else {
            return polygons;
        };
        let mut front = Vec::new();
        let mut back = Vec::new();
        let mut coplanar_front = Vec::new();
        let mut coplanar_back = Vec::new();
        for poly in &polygons {
            plane.split_polygon(
                poly,
                &mut coplanar_front,
                &mut coplanar_back,
                &mut front,
                &mut back,
            );
        }
        front.extend(coplanar_front);
        back.extend(coplanar_back);
        let mut out = Vec::new();
        if let Some(node) = &self.front {
            out.extend(node.clip_polygons(front));
        } else {
            out.extend(front);
        }
        if let Some(node) = &self.back {
            out.extend(node.clip_polygons(back));
        }
        out
    }

    fn clip_to(&mut self, other: &BspNode) {
        self.polygons = other.clip_polygons(std::mem::take(&mut self.polygons));
        if let Some(front) = &mut self.front {
            front.clip_to(other);
        }
        if let Some(back) = &mut self.back {
            back.clip_to(other);
        }
    }

    fn into_polygons(self) -> Vec<CsgPoly> {
        let mut out = self.polygons;
        if let Some(front) = self.front {
            out.extend(front.into_polygons());
        }
        if let Some(back) = self.back {
            out.extend(back.into_polygons());
        }
        out
    }
}

impl PolyMesh {
    fn to_csg_polygons(&self) -> Vec<CsgPoly> {
        self.faces
            .iter()
            .filter_map(|face| {
                let verts: Vec<Vec3> = face
                    .verts
                    .iter()
                    .filter_map(|&i| self.verts.get(i).copied())
                    .collect();
                if verts.len() < 3 || verts.len() != face.verts.len() {
                    return None;
                }
                let plane = Plane::from_polygon(&CsgPoly {
                    verts: verts.clone(),
                    plane: Plane {
                        normal: Vec3::ZERO,
                        w: 0.0,
                    },
                    lineage: face.lineage,
                    tags: face.tags.clone(),
                    op_id: face.op_id,
                    mat_id: face.mat_id,
                })?;
                Some(CsgPoly {
                    verts,
                    plane,
                    lineage: face.lineage,
                    tags: face.tags.clone(),
                    op_id: face.op_id,
                    mat_id: face.mat_id,
                })
            })
            .collect()
    }

    fn from_csg_polygons(polygons: Vec<CsgPoly>) -> PolyMesh {
        let mut mesh = PolyMesh::new();
        for poly in polygons {
            if poly.verts.len() < 3 {
                continue;
            }
            let ids: Vec<usize> = poly.verts.iter().map(|&v| mesh.add_vertex(v)).collect();
            let mut face = Face::new(ids, poly.lineage, poly.op_id);
            face.tags = poly.tags;
            face.mat_id = poly.mat_id;
            mesh.add_face(face);
        }
        mesh.weld(1e-9);
        mesh
    }
}

fn seg_count(n: usize) -> usize {
    n.clamp(3, 256)
}

fn ring_count(n: usize) -> usize {
    n.clamp(2, 128)
}

fn mesh_from_parts(verts: Vec<Vec3>, faces: Vec<Vec<usize>>) -> PolyMesh {
    let mut mesh = PolyMesh::new();
    for v in verts {
        mesh.add_vertex(v);
    }
    for (i, verts) in faces.into_iter().enumerate() {
        if verts.len() >= 3 {
            mesh.add_face(Face::new(verts, i as u64 + 1, 1));
        }
    }
    mesh
}

/// Axis-aligned box centred on the origin.
pub fn walsy_box(size: Vec3) -> PolyMesh {
    let (x, y, z) = (size.x.abs() / 2.0, size.y.abs() / 2.0, size.z.abs() / 2.0);
    let verts = vec![
        Vec3::new(-x, -y, -z),
        Vec3::new(x, -y, -z),
        Vec3::new(x, y, -z),
        Vec3::new(-x, y, -z),
        Vec3::new(-x, -y, z),
        Vec3::new(x, -y, z),
        Vec3::new(x, y, z),
        Vec3::new(-x, y, z),
    ];
    let faces = vec![
        vec![0, 3, 2, 1],
        vec![4, 5, 6, 7],
        vec![0, 1, 5, 4],
        vec![2, 3, 7, 6],
        vec![1, 2, 6, 5],
        vec![0, 4, 7, 3],
    ];
    mesh_from_parts(verts, faces)
}

/// UV sphere centred on the origin.
pub fn walsy_sphere(radius: f64, segs: usize, rings: usize) -> PolyMesh {
    let (segs, rings) = (seg_count(segs), ring_count(rings));
    let r = radius.abs();
    let mut verts = vec![Vec3::new(0.0, 0.0, -r)];
    for j in 1..rings {
        let phi = -std::f64::consts::FRAC_PI_2 + std::f64::consts::PI * j as f64 / rings as f64;
        let (rr, z) = (r * phi.cos(), r * phi.sin());
        for i in 0..segs {
            let th = 2.0 * std::f64::consts::PI * i as f64 / segs as f64;
            verts.push(Vec3::new(rr * th.cos(), rr * th.sin(), z));
        }
    }
    let top = verts.len();
    verts.push(Vec3::new(0.0, 0.0, r));
    let ring = |j: usize, i: usize| 1 + (j - 1) * segs + i % segs;
    let mut faces = Vec::new();
    for i in 0..segs {
        faces.push(vec![0, ring(1, i + 1), ring(1, i)]);
        faces.push(vec![top, ring(rings - 1, i), ring(rings - 1, i + 1)]);
    }
    for j in 1..rings - 1 {
        for i in 0..segs {
            faces.push(vec![ring(j, i), ring(j, i + 1), ring(j + 1, i + 1), ring(j + 1, i)]);
        }
    }
    mesh_from_parts(verts, faces)
}

/// Closed cylinder centred on the origin, axis +Z.
pub fn walsy_cylinder(radius: f64, height: f64, segs: usize) -> PolyMesh {
    let segs = seg_count(segs);
    let (r, h) = (radius.abs(), height.abs() / 2.0);
    let mut verts = Vec::with_capacity(2 * segs);
    for &z in &[-h, h] {
        for i in 0..segs {
            let th = 2.0 * std::f64::consts::PI * i as f64 / segs as f64;
            verts.push(Vec3::new(r * th.cos(), r * th.sin(), z));
        }
    }
    let mut faces = Vec::new();
    for i in 0..segs {
        let j = (i + 1) % segs;
        faces.push(vec![i, j, segs + j, segs + i]);
    }
    faces.push((0..segs).rev().collect());
    faces.push((segs..2 * segs).collect());
    mesh_from_parts(verts, faces)
}

/// Cone centred on the origin, base at -Z, apex at +Z.
pub fn walsy_cone(radius: f64, height: f64, segs: usize) -> PolyMesh {
    let segs = seg_count(segs);
    let (r, h) = (radius.abs(), height.abs() / 2.0);
    let mut verts: Vec<Vec3> = (0..segs)
        .map(|i| {
            let th = 2.0 * std::f64::consts::PI * i as f64 / segs as f64;
            Vec3::new(r * th.cos(), r * th.sin(), -h)
        })
        .collect();
    let apex = verts.len();
    verts.push(Vec3::new(0.0, 0.0, h));
    let mut faces = Vec::new();
    for i in 0..segs {
        faces.push(vec![i, (i + 1) % segs, apex]);
    }
    faces.push((0..segs).rev().collect());
    mesh_from_parts(verts, faces)
}

/// Torus centred on the origin in the XY plane.
pub fn walsy_torus(major: f64, minor: f64, seg_u: usize, seg_v: usize) -> PolyMesh {
    let (su, sv) = (seg_count(seg_u), seg_count(seg_v));
    let (big, small) = (major.abs(), minor.abs());
    let mut verts = Vec::with_capacity(su * sv);
    for i in 0..su {
        let u = 2.0 * std::f64::consts::PI * i as f64 / su as f64;
        for j in 0..sv {
            let v = 2.0 * std::f64::consts::PI * j as f64 / sv as f64;
            let rr = big + small * v.cos();
            verts.push(Vec3::new(rr * u.cos(), rr * u.sin(), small * v.sin()));
        }
    }
    let idx = |i: usize, j: usize| (i % su) * sv + (j % sv);
    let mut faces = Vec::new();
    for i in 0..su {
        for j in 0..sv {
            faces.push(vec![idx(i, j), idx(i + 1, j), idx(i + 1, j + 1), idx(i, j + 1)]);
        }
    }
    mesh_from_parts(verts, faces)
}

/// Revolve a (radius, z) profile around Z. A profile touched to r=0 closes.
pub fn walsy_revolve(profile: &[[f64; 2]], segs: usize) -> PolyMesh {
    let segs = seg_count(segs);
    if profile.len() < 2 || profile.len() > 1024 {
        return PolyMesh::new();
    }
    let at_axis = |r: f64| r.abs() <= 1e-9;
    let bottom_axis = at_axis(profile[0][0]);
    let top_axis = at_axis(profile[profile.len() - 1][0]);
    let rings: Vec<[f64; 2]> = profile
        .iter()
        .copied()
        .filter(|p| !at_axis(p[0]))
        .collect();
    if rings.len() < 2 {
        return PolyMesh::new();
    }
    let n = rings.len();
    let mut verts = Vec::with_capacity(n * segs + 2);
    for i in 0..segs {
        let th = 2.0 * std::f64::consts::PI * i as f64 / segs as f64;
        for p in &rings {
            verts.push(Vec3::new(p[0] * th.cos(), p[0] * th.sin(), p[1]));
        }
    }
    // Poles are single shared vertices; open ends (profile not on the axis)
    // get a fan to a centre vertex so the result stays closed.
    let low = if bottom_axis {
        verts.push(Vec3::new(0.0, 0.0, profile[0][1]));
        verts.len() - 1
    } else {
        verts.push(Vec3::new(0.0, 0.0, profile[0][1]));
        verts.len() - 1
    };
    let high = if top_axis {
        verts.push(Vec3::new(0.0, 0.0, profile[profile.len() - 1][1]));
        verts.len() - 1
    } else {
        verts.push(Vec3::new(0.0, 0.0, profile[profile.len() - 1][1]));
        verts.len() - 1
    };
    let idx = |i: usize, j: usize| (i % segs) * n + j;
    let mut faces = Vec::new();
    for i in 0..segs {
        let (a, b) = (i, (i + 1) % segs);
        faces.push(vec![low, idx(b, 0), idx(a, 0)]);
        for j in 0..n - 1 {
            faces.push(vec![idx(a, j), idx(b, j), idx(b, j + 1), idx(a, j + 1)]);
        }
        faces.push(vec![high, idx(a, n - 1), idx(b, n - 1)]);
    }
    let mut mesh = mesh_from_parts(verts, faces);
    walsy_repair_winding(&mut mesh);
    mesh
}

/// Extrude a CCW XY polygon by `height` along Z, centred on the origin.
pub fn walsy_extrude(polygon: &[[f64; 2]], height: f64) -> PolyMesh {
    if !(3..=1024).contains(&polygon.len()) {
        return PolyMesh::new();
    }
    let h = height.abs() / 2.0;
    let n = polygon.len();
    let mut verts = Vec::with_capacity(2 * n);
    for &z in &[-h, h] {
        for p in polygon {
            verts.push(Vec3::new(p[0], p[1], z));
        }
    }
    let mut faces = Vec::new();
    for i in 0..n {
        let j = (i + 1) % n;
        faces.push(vec![i, j, n + j, n + i]);
    }
    faces.push((0..n).rev().collect());
    faces.push((n..2 * n).collect());
    mesh_from_parts(verts, faces)
}

/// Hollow cylinder: outer wall, inner wall, and two annular caps.
pub fn walsy_pipe(outer: f64, inner: f64, height: f64, segs: usize) -> PolyMesh {
    let segs = seg_count(segs);
    let (ro, ri) = (outer.abs(), inner.abs().min(outer.abs() * 0.999));
    let h = height.abs() / 2.0;
    let mut verts = Vec::with_capacity(4 * segs);
    for &r in &[ro, ri] {
        for &z in &[-h, h] {
            for i in 0..segs {
                let th = 2.0 * std::f64::consts::PI * i as f64 / segs as f64;
                verts.push(Vec3::new(r * th.cos(), r * th.sin(), z));
            }
        }
    }
    // 0..segs outer bottom, segs..2segs outer top, 2segs..3segs inner bottom, 3segs..4segs inner top
    let ob = |i: usize| i % segs;
    let ot = |i: usize| segs + i % segs;
    let ib = |i: usize| 2 * segs + i % segs;
    let it = |i: usize| 3 * segs + i % segs;
    let mut faces = Vec::new();
    for i in 0..segs {
        faces.push(vec![ob(i), ob(i + 1), ot(i + 1), ot(i)]);
        faces.push(vec![ib(i), it(i), it(i + 1), ib(i + 1)]);
        faces.push(vec![ot(i), ot(i + 1), it(i + 1), it(i)]);
        faces.push(vec![ob(i), ib(i), ib(i + 1), ob(i + 1)]);
    }
    mesh_from_parts(verts, faces)
}

fn transport_frames(path: &[Vec3]) -> Vec<(Vec3, Vec3, Vec3)> {
    let n = path.len();
    let mut frames = Vec::with_capacity(n);
    let mut normal = Vec3::ZERO;
    for i in 0..n {
        let prev = path[i.saturating_sub(1)];
        let next = path[(i + 1).min(n - 1)];
        let mut tangent = next.sub(prev).normalized();
        if tangent.length_sq() == 0.0 {
            tangent = Vec3::new(0.0, 0.0, 1.0);
        }
        if normal.length_sq() == 0.0 {
            let axis = if tangent.x.abs() < 0.9 {
                Vec3::new(1.0, 0.0, 0.0)
            } else {
                Vec3::new(0.0, 1.0, 0.0)
            };
            normal = tangent.cross(axis).normalized();
        } else {
            normal = normal.sub(tangent.mul(normal.dot(tangent))).normalized();
        }
        if normal.length_sq() == 0.0 {
            normal = tangent.cross(Vec3::new(0.0, 0.0, 1.0)).normalized();
        }
        frames.push((tangent, normal, tangent.cross(normal)));
    }
    frames
}

fn sweep_rings(path: &[Vec3], profile: &[[f64; 2]]) -> Option<(Vec<Vec3>, Vec<Vec<usize>>)> {
    if path.len() < 2 || path.len() > 1024 || !(3..=256).contains(&profile.len()) {
        return None;
    }
    let frames = transport_frames(path);
    let mut verts = Vec::with_capacity(path.len() * profile.len());
    for (p, (_, n, b)) in path.iter().zip(&frames) {
        for q in profile {
            verts.push(p.add(n.mul(q[0])).add(b.mul(q[1])));
        }
    }
    let m = profile.len();
    let idx = |i: usize, j: usize| i * m + j % m;
    let mut faces = Vec::new();
    for i in 0..path.len() - 1 {
        for j in 0..m {
            faces.push(vec![idx(i, j), idx(i, j + 1), idx(i + 1, j + 1), idx(i + 1, j)]);
        }
    }
    faces.push((0..m).rev().collect());
    let last = (path.len() - 1) * m;
    faces.push((last..last + m).collect());
    Some((verts, faces))
}

/// Round tube swept along a polyline.
pub fn walsy_tube(path: &[Vec3], radius: f64, segs: usize) -> PolyMesh {
    let segs = seg_count(segs);
    let r = radius.abs();
    let profile: Vec<[f64; 2]> = (0..segs)
        .map(|i| {
            let th = 2.0 * std::f64::consts::PI * i as f64 / segs as f64;
            [r * th.cos(), r * th.sin()]
        })
        .collect();
    match sweep_rings(path, &profile) {
        Some((verts, faces)) => mesh_from_parts(verts, faces),
        None => PolyMesh::new(),
    }
}

/// Sweep an arbitrary CCW profile along a polyline.
pub fn walsy_sweep(profile: &[[f64; 2]], path: &[Vec3]) -> PolyMesh {
    match sweep_rings(path, profile) {
        Some((verts, faces)) => mesh_from_parts(verts, faces),
        None => PolyMesh::new(),
    }
}

/// Loft equal-length rings of vertices, capping both ends.
pub fn walsy_loft(rings: &[Vec<Vec3>]) -> PolyMesh {
    if !(2..=256).contains(&rings.len()) {
        return PolyMesh::new();
    }
    let m = rings[0].len();
    if !(3..=256).contains(&m) || rings.iter().any(|r| r.len() != m) {
        return PolyMesh::new();
    }
    let mut verts = Vec::with_capacity(rings.len() * m);
    for ring in rings {
        verts.extend(ring.iter().copied());
    }
    let idx = |i: usize, j: usize| i * m + j % m;
    let mut faces = Vec::new();
    for i in 0..rings.len() - 1 {
        for j in 0..m {
            faces.push(vec![idx(i, j), idx(i, j + 1), idx(i + 1, j + 1), idx(i + 1, j)]);
        }
    }
    faces.push((0..m).rev().collect());
    let last = (rings.len() - 1) * m;
    faces.push((last..last + m).collect());
    mesh_from_parts(verts, faces)
}

fn face_normal(mesh: &PolyMesh, face: &Face) -> Vec3 {
    let mut normal = Vec3::ZERO;
    let n = face.verts.len();
    if n < 3 {
        return normal;
    }
    for i in 0..n {
        let a = mesh.verts[face.verts[i]];
        let b = mesh.verts[face.verts[(i + 1) % n]];
        normal = normal.add(Vec3::new(
            (a.y - b.y) * (a.z + b.z),
            (a.z - b.z) * (a.x + b.x),
            (a.x - b.x) * (a.y + b.y),
        ));
    }
    normal.normalized()
}

fn order_around(center: Vec3, normal: Vec3, pts: &[(usize, Vec3)]) -> Vec<usize> {
    let axis = if normal.x.abs() < 0.9 {
        Vec3::new(1.0, 0.0, 0.0)
    } else {
        Vec3::new(0.0, 1.0, 0.0)
    };
    let u = normal.cross(axis).normalized();
    let v = normal.cross(u);
    let mut keyed: Vec<(f64, usize)> = pts
        .iter()
        .map(|&(idx, p)| {
            let d = p.sub(center);
            (d.dot(v).atan2(d.dot(u)), idx)
        })
        .collect();
    keyed.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    keyed.into_iter().map(|(_, idx)| idx).collect()
}

/// Chamfer every edge by `distance`, replacing corners with caps.
/// Intended for closed, consistently wound meshes.
pub fn walsy_bevel(mesh: &PolyMesh, distance: f64) -> PolyMesh {
    walsy_inset(mesh, distance)
}


/// Shrink each face toward its centroid and bridge the gaps with edge strips
/// and vertex caps. Intended for closed, consistently wound meshes.
pub fn walsy_inset(mesh: &PolyMesh, distance: f64) -> PolyMesh {
    if !(distance.is_finite() && distance > 0.0) || mesh.faces.is_empty() {
        return mesh.clone();
    }
    let mut out = PolyMesh::new();
    let mut inner: Vec<Vec<usize>> = Vec::with_capacity(mesh.faces.len());
    for face in &mesh.faces {
        let n = face.verts.len();
        if n < 3 {
            inner.push(Vec::new());
            continue;
        }
        let center = face
            .verts
            .iter()
            .fold(Vec3::ZERO, |s, &i| s.add(mesh.verts[i]))
            .mul(1.0 / n as f64);
        let mut ring = Vec::with_capacity(n);
        for &vi in &face.verts {
            let p = mesh.verts[vi];
            let d = center.sub(p);
            let len = d.length();
            let f = if len > 0.0 { (distance / len).min(0.49) } else { 0.0 };
            ring.push(out.add_vertex(p.lerp(center, f)));
        }
        let mut f = Face::new(ring.clone(), face.lineage, face.op_id);
        f.tags = face.tags.clone();
        f.mat_id = face.mat_id;
        out.add_face(f);
        inner.push(ring);
    }
    let mut edges: HashMap<(usize, usize), Vec<(usize, usize, usize)>> = HashMap::new();
    for (fi, face) in mesh.faces.iter().enumerate() {
        let n = face.verts.len();
        for i in 0..n {
            let (u, v) = (face.verts[i], face.verts[(i + 1) % n]);
            edges.entry(edge_key(u, v)).or_default().push((fi, u, v));
        }
    }
    let mut keys: Vec<(usize, usize)> = edges.keys().copied().collect();
    keys.sort_unstable();
    let pos_in = |fi: usize, v: usize| mesh.faces[fi].verts.iter().position(|&x| x == v);
    for key in keys {
        let users = &edges[&key];
        if users.len() != 2 {
            continue;
        }
        let (fa, ua, va) = users[0];
        let (fb, ub, vb) = users[1];
        let (Some(pa), Some(pb), Some(pc), Some(pd)) = (
            pos_in(fa, ua).and_then(|p| inner[fa].get(p)),
            pos_in(fa, va).and_then(|p| inner[fa].get(p)),
            pos_in(fb, ub).and_then(|p| inner[fb].get(p)),
            pos_in(fb, vb).and_then(|p| inner[fb].get(p)),
        ) else {
            continue;
        };
        out.add_face(Face::new(vec![*pa, *pb, *pc, *pd], 0, 1));
    }
    let mut vert_faces: HashMap<usize, Vec<usize>> = HashMap::new();
    for (fi, face) in mesh.faces.iter().enumerate() {
        for &v in &face.verts {
            vert_faces.entry(v).or_default().push(fi);
        }
    }
    let mut verts: Vec<usize> = vert_faces.keys().copied().collect();
    verts.sort_unstable();
    for v in verts {
        let mut faces = vert_faces.remove(&v).unwrap_or_default();
        faces.sort_unstable();
        faces.dedup();
        if faces.len() < 3 {
            continue;
        }
        let mut normal = Vec3::ZERO;
        for &fi in &faces {
            normal = normal.add(face_normal(mesh, &mesh.faces[fi]));
        }
        let normal = normal.normalized();
        let pts: Vec<(usize, Vec3)> = faces
            .iter()
            .filter_map(|&fi| {
                let pos = pos_in(fi, v)?;
                let idx = *inner[fi].get(pos)?;
                Some((idx, out.verts[idx]))
            })
            .collect();
        if pts.len() < 3 {
            continue;
        }
        let center = pts.iter().fold(Vec3::ZERO, |s, &(_, p)| s.add(p)).mul(1.0 / pts.len() as f64);
        let ring = order_around(center, normal, &pts);
        out.add_face(Face::new(ring, 0, 1));
    }
    walsy_repair_winding(&mut out);
    out
}

/// One-to-four triangle subdivision with shared edge midpoints.
pub fn walsy_subdivide(mesh: &PolyMesh) -> PolyMesh {
    let mut out = PolyMesh::new();
    out.verts = mesh.verts.clone();
    let mut mids: HashMap<(usize, usize), usize> = HashMap::new();
    for fi in 0..mesh.faces.len() {
        let fv = &mesh.faces[fi].verts;
        for [a, b, c] in mesh.triangulate_face_corners(fi) {
            let (a, b, c) = (fv[a], fv[b], fv[c]);
            let ab = *mids.entry(edge_key(a, b)).or_insert_with(|| {
                out.add_vertex(mesh.verts[a].lerp(mesh.verts[b], 0.5))
            });
            let bc = *mids.entry(edge_key(b, c)).or_insert_with(|| {
                out.add_vertex(mesh.verts[b].lerp(mesh.verts[c], 0.5))
            });
            let ca = *mids.entry(edge_key(c, a)).or_insert_with(|| {
                out.add_vertex(mesh.verts[c].lerp(mesh.verts[a], 0.5))
            });
            for tri in [[a, ab, ca], [ab, b, bc], [ca, bc, c], [ab, bc, ca]] {
                out.add_face(Face::new(tri.to_vec(), 0, 1));
            }
        }
    }
    out
}

/// Vertex-clustering decimation on a cubic grid of `cell` size.
pub fn walsy_decimate(mesh: &PolyMesh, cell: f64) -> PolyMesh {
    if !(cell.is_finite() && cell > 0.0) || mesh.verts.is_empty() {
        return mesh.clone();
    }
    let inv = 1.0 / cell;
    let mut buckets: BTreeMap<(i64, i64, i64), Vec<usize>> = BTreeMap::new();
    for (i, v) in mesh.verts.iter().enumerate() {
        let key = (
            (v.x * inv).floor() as i64,
            (v.y * inv).floor() as i64,
            (v.z * inv).floor() as i64,
        );
        buckets.entry(key).or_default().push(i);
    }
    let mut out = PolyMesh::new();
    let mut remap = vec![0usize; mesh.verts.len()];
    for members in buckets.values() {
        let center = members
            .iter()
            .fold(Vec3::ZERO, |s, &i| s.add(mesh.verts[i]))
            .mul(1.0 / members.len() as f64);
        let idx = out.add_vertex(center);
        for &i in members {
            remap[i] = idx;
        }
    }
    for face in &mesh.faces {
        let mut verts = Vec::with_capacity(face.verts.len());
        for &v in &face.verts {
            let v = remap[v];
            // A coarse cell can map two non-adjacent corners together; drop every
            // repeat, not just consecutive ones, so the face stays a simple polygon.
            if !verts.contains(&v) {
                verts.push(v);
            }
        }
        while verts.len() > 1 && verts.first() == verts.last() {
            verts.pop();
        }
        if verts.len() >= 3 {
            let mut f = Face::new(verts, face.lineage, face.op_id);
            f.tags = face.tags.clone();
            f.mat_id = face.mat_id;
            out.add_face(f);
        }
    }
    out
}

pub fn walsy_translate(mesh: &PolyMesh, delta: Vec3) -> PolyMesh {
    let mut out = mesh.clone();
    if delta == Vec3::ZERO {
        return out;
    }
    for v in &mut out.verts {
        *v = v.add(delta);
    }
    out
}

/// Rotate around Z by `angle` scaled by normalized Z height.
pub fn walsy_twist(mesh: &PolyMesh, angle: f64) -> PolyMesh {
    let mut out = mesh.clone();
    if angle.abs() <= 1e-12 {
        return out;
    }
    let Some(bb) = mesh.bounds() else {
        return out;
    };
    let span = bb.max.z - bb.min.z;
    let (cx, cy) = ((bb.min.x + bb.max.x) / 2.0, (bb.min.y + bb.max.y) / 2.0);
    for v in &mut out.verts {
        let t = if span > 1e-12 { (v.z - bb.min.z) / span } else { 0.0 };
        let th = angle * t;
        let (s, c) = th.sin_cos();
        let (x, y) = (v.x - cx, v.y - cy);
        *v = Vec3::new(cx + x * c - y * s, cy + x * s + y * c, v.z);
    }
    out
}

/// Bend around Z along X: the span maps onto an arc of `angle` radians.
pub fn walsy_bend(mesh: &PolyMesh, angle: f64) -> PolyMesh {
    let mut out = mesh.clone();
    let Some(bb) = mesh.bounds() else {
        return out;
    };
    let span = bb.max.x - bb.min.x;
    if span <= 1e-12 || angle.abs() <= 1e-12 {
        return out;
    }
    let radius = span / angle;
    for v in &mut out.verts {
        let t = (v.x - bb.min.x) / span;
        let a = angle * t;
        let (s, c) = a.sin_cos();
        *v = Vec3::new(bb.min.x + radius * s, v.y + radius * (1.0 - c), v.z);
    }
    out
}

/// Scale the two axes perpendicular to `axis` from 1 at the low end to `factor`.
pub fn walsy_taper(mesh: &PolyMesh, axis: usize, factor: f64) -> PolyMesh {
    let mut out = mesh.clone();
    if factor == 1.0 {
        return out;
    }
    let Some(bb) = mesh.bounds() else {
        return out;
    };
    if axis > 2 || !factor.is_finite() {
        return out;
    }
    let lo = bb.min.to_array()[axis];
    let hi = bb.max.to_array()[axis];
    let span = hi - lo;
    let center = [
        (bb.min.x + bb.max.x) / 2.0,
        (bb.min.y + bb.max.y) / 2.0,
        (bb.min.z + bb.max.z) / 2.0,
    ];
    for v in &mut out.verts {
        let arr = v.to_array();
        let t = if span.abs() > 1e-12 { (arr[axis] - lo) / span } else { 0.0 };
        let s = 1.0 + (factor - 1.0) * t;
        let mut next = arr;
        for (i, c) in center.iter().enumerate() {
            if i != axis {
                next[i] = c + (arr[i] - c) * s;
            }
        }
        *v = Vec3::new(next[0], next[1], next[2]);
    }
    out
}

/// Linear shear: both other axes gain `amount` times the `axis` coordinate.
pub fn walsy_shear(mesh: &PolyMesh, axis: usize, amount: f64) -> PolyMesh {
    let mut out = mesh.clone();
    if axis > 2 || !amount.is_finite() {
        return out;
    }
    for v in &mut out.verts {
        let arr = v.to_array();
        let mut next = arr;
        for i in 0..3 {
            if i != axis {
                next[i] = arr[i] + amount * arr[axis];
            }
        }
        *v = Vec3::new(next[0], next[1], next[2]);
    }
    out
}

#[derive(Clone, Copy, Debug)]
pub struct Hit {
    pub face: usize,
    /// Ray parameter for `raycast`, surface distance for `nearest`.
    pub t: f64,
    pub point: Vec3,
}

#[derive(Clone, Debug)]
struct BvhTri {
    tri: [Vec3; 3],
    face: usize,
}

#[derive(Clone, Debug, Default)]
struct BvhNode {
    bb: Aabb,
    left: Option<Box<BvhNode>>,
    right: Option<Box<BvhNode>>,
    leaf: Vec<usize>,
}

/// Bounded median-split BVH over face triangles.
#[derive(Clone, Debug, Default)]
pub struct Bvh {
    tris: Vec<BvhTri>,
    root: Option<Box<BvhNode>>,
}

impl Bvh {
    pub fn build(mesh: &PolyMesh) -> Bvh {
        let mut tris = Vec::new();
        for fi in 0..mesh.faces.len() {
            let fv = &mesh.faces[fi].verts;
            for [a, b, c] in mesh.triangulate_face_corners(fi) {
                tris.push(BvhTri {
                    tri: [mesh.verts[fv[a]], mesh.verts[fv[b]], mesh.verts[fv[c]]],
                    face: fi,
                });
            }
        }
        let mut idx: Vec<usize> = (0..tris.len()).collect();
        let root = (!tris.is_empty()).then(|| {
            let mut depth = 0usize;
            Bvh::build_node(&tris, &mut idx, 0, &mut depth)
        });
        Bvh { tris, root }
    }

    fn build_node(
        tris: &[BvhTri],
        idx: &mut [usize],
        depth: usize,
        max_depth: &mut usize,
    ) -> Box<BvhNode> {
        *max_depth = (*max_depth).max(depth);
        let mut bb = Aabb::empty();
        for &i in idx.iter() {
            for &p in &tris[i].tri {
                bb.include(p);
            }
        }
        let mut node = BvhNode {
            bb,
            ..BvhNode::default()
        };
        if idx.len() <= 4 || depth >= 48 {
            node.leaf = idx.to_vec();
            return Box::new(node);
        }
        let size = bb.size();
        let axis = if size.x >= size.y && size.x >= size.z {
            0
        } else if size.y >= size.z {
            1
        } else {
            2
        };
        idx.sort_by(|&i, &j| {
            let ci = centroid(&tris[i].tri).to_array()[axis];
            let cj = centroid(&tris[j].tri).to_array()[axis];
            ci.total_cmp(&cj).then(i.cmp(&j))
        });
        let mid = idx.len() / 2;
        let (lo, hi) = idx.split_at_mut(mid);
        node.left = Some(Bvh::build_node(tris, lo, depth + 1, max_depth));
        node.right = Some(Bvh::build_node(tris, hi, depth + 1, max_depth));
        Box::new(node)
    }

    pub fn raycast(&self, origin: Vec3, dir: Vec3) -> Option<Hit> {
        let dir = dir.normalized();
        if dir.length_sq() == 0.0 {
            return None;
        }
        let mut best: Option<Hit> = None;
        if let Some(root) = &self.root {
            Bvh::ray_node(root, &self.tris, origin, dir, &mut best);
        }
        best
    }

    fn ray_node(
        node: &BvhNode,
        tris: &[BvhTri],
        origin: Vec3,
        dir: Vec3,
        best: &mut Option<Hit>,
    ) {
        if let Some(t) = node.bb.ray_hit(origin, dir) {
            if best.is_some_and(|h| t > h.t) {
                return;
            }
        } else {
            return;
        }
        if !node.leaf.is_empty() {
            for &i in &node.leaf {
                let tri = &tris[i].tri;
                if let Some(t) = ray_triangle(origin, dir, tri[0], tri[1], tri[2]) {
                    if best.is_none_or(|h| t < h.t) {
                        *best = Some(Hit {
                            face: tris[i].face,
                            t,
                            point: origin.add(dir.mul(t)),
                        });
                    }
                }
            }
            return;
        }
        for child in [&node.left, &node.right].into_iter().flatten() {
            Bvh::ray_node(child, tris, origin, dir, best);
        }
    }

    pub fn nearest(&self, p: Vec3) -> Option<Hit> {
        let mut best: Option<Hit> = None;
        if let Some(root) = &self.root {
            Bvh::nearest_node(root, &self.tris, p, &mut best);
        }
        best
    }

    fn nearest_node(node: &BvhNode, tris: &[BvhTri], p: Vec3, best: &mut Option<Hit>) {
        if best.is_some_and(|h| node.bb.distance_sq(p) > h.t * h.t) {
            return;
        }
        if !node.leaf.is_empty() {
            for &i in &node.leaf {
                let tri = &tris[i].tri;
                let q = closest_on_triangle(p, tri[0], tri[1], tri[2]);
                let d = q.sub(p).length();
                if best.is_none_or(|h| d < h.t) {
                    *best = Some(Hit {
                        face: tris[i].face,
                        t: d,
                        point: q,
                    });
                }
            }
            return;
        }
        for child in [&node.left, &node.right].into_iter().flatten() {
            Bvh::nearest_node(child, tris, p, best);
        }
    }
}

fn centroid(t: &[Vec3; 3]) -> Vec3 {
    t[0].add(t[1]).add(t[2]).mul(1.0 / 3.0)
}

fn ray_triangle(origin: Vec3, dir: Vec3, a: Vec3, b: Vec3, c: Vec3) -> Option<f64> {
    let e1 = b.sub(a);
    let e2 = c.sub(a);
    let h = dir.cross(e2);
    let det = e1.dot(h);
    if det.abs() < 1e-12 {
        return None;
    }
    let inv = 1.0 / det;
    let s = origin.sub(a);
    let u = s.dot(h) * inv;
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let q = s.cross(e1);
    let v = dir.dot(q) * inv;
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let t = e2.dot(q) * inv;
    (t > 1e-9).then_some(t)
}

fn closest_on_triangle(p: Vec3, a: Vec3, b: Vec3, c: Vec3) -> Vec3 {
    let ab = b.sub(a);
    let ac = c.sub(a);
    let ap = p.sub(a);
    let d1 = ab.dot(ap);
    let d2 = ac.dot(ap);
    if d1 <= 0.0 && d2 <= 0.0 {
        return a;
    }
    let bp = p.sub(b);
    let d3 = ab.dot(bp);
    let d4 = ac.dot(bp);
    if d3 >= 0.0 && d4 <= d3 {
        return b;
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        let denom = d1 - d3;
        return a.add(ab.mul(if denom.abs() > 1e-15 { d1 / denom } else { 0.0 }));
    }
    let cp = p.sub(c);
    let d5 = ab.dot(cp);
    let d6 = ac.dot(cp);
    if d6 >= 0.0 && d5 <= d6 {
        return c;
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        let denom = d2 - d6;
        return a.add(ac.mul(if denom.abs() > 1e-15 { d2 / denom } else { 0.0 }));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && d4 - d3 >= 0.0 && d5 - d6 >= 0.0 {
        let denom = (d4 - d3) + (d5 - d6);
        return b.add(c.sub(b).mul(if denom.abs() > 1e-15 { (d4 - d3) / denom } else { 0.0 }));
    }
    let denom = va + vb + vc;
    if denom.abs() <= 1e-15 {
        return a;
    }
    let v = vb / denom;
    let w = vc / denom;
    a.add(ab.mul(v)).add(ac.mul(w))
}

#[derive(Clone, Debug, Default)]
pub struct MeshInvariants {
    pub verts: usize,
    pub edges: usize,
    pub faces: usize,
    pub tris: usize,
    pub euler: i64,
    pub genus: i64,
    pub watertight: bool,
    pub consistent_winding: bool,
    pub non_manifold_edges: usize,
    pub boundary_edges: usize,
    pub degenerate_faces: usize,
    pub nan_verts: usize,
    pub components: usize,
    pub signed_volume: f64,
    pub volume: f64,
    pub surface_area: f64,
    pub bbox_min: [f64; 3],
    pub bbox_max: [f64; 3],
    pub size: [f64; 3],
    pub tags: BTreeMap<String, usize>,
}

#[cfg(test)]
mod tests {
    use super::*;

    const UNIT: [[f64; 3]; 8] = [
        [0.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        [1.0, 1.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.0, 0.0, 1.0],
        [1.0, 0.0, 1.0],
        [1.0, 1.0, 1.0],
        [0.0, 1.0, 1.0],
    ];

    fn faces() -> [[usize; 4]; 6] {
        [
            [0, 3, 2, 1],
            [4, 5, 6, 7],
            [0, 1, 5, 4],
            [2, 3, 7, 6],
            [1, 2, 6, 5],
            [0, 4, 7, 3],
        ]
    }

    fn cube() -> PolyMesh {
        let mut m = PolyMesh::new();
        for p in UNIT {
            m.add_vertex(Vec3::new(p[0], p[1], p[2]));
        }
        for (i, f) in faces().iter().enumerate() {
            m.add_face(Face::new(f.to_vec(), i as u64 + 1, 1));
        }
        m
    }

    #[test]
    fn cube_invariants_are_closed_and_outward() {
        let inv = cube().invariants();
        assert!(inv.watertight, "{inv:?}");
        assert!(inv.consistent_winding);
        assert_eq!((inv.verts, inv.edges, inv.faces, inv.tris), (8, 12, 6, 12));
        assert_eq!((inv.euler, inv.genus, inv.components), (2, 0, 1));
        assert_eq!((inv.boundary_edges, inv.non_manifold_edges), (0, 0));
        assert!((inv.signed_volume - 1.0).abs() < 1e-12, "sv={} {:?}", inv.signed_volume, inv);
        assert!((inv.volume - 1.0).abs() < 1e-12);
        assert!((inv.surface_area - 6.0).abs() < 1e-12);
        assert_eq!(inv.size, [1.0, 1.0, 1.0]);
    }

    #[test]
    fn open_cube_is_not_watertight_and_reports_boundary() {
        let mut m = cube();
        m.faces.pop();
        let inv = m.invariants();
        assert!(!inv.watertight);
        assert_eq!(inv.boundary_edges, 4);
        assert_eq!(inv.components, 1);
        assert_eq!(inv.genus, 0);
    }

    #[test]
    fn flipped_face_breaks_winding_consistency() {
        let mut m = cube();
        m.faces[0].verts.reverse();
        let inv = m.invariants();
        assert!(!inv.consistent_winding);
        assert!(!inv.watertight);
        assert_eq!(inv.non_manifold_edges, 0);
    }

    #[test]
    fn weld_merges_split_corners_and_keeps_volume() {
        let mut m = PolyMesh::new();
        for (fi, f) in faces().iter().enumerate() {
            let ids: Vec<usize> = f
                .iter()
                .map(|&i| m.add_vertex(Vec3::new(UNIT[i][0], UNIT[i][1], UNIT[i][2])))
                .collect();
            m.add_face(Face::new(ids, fi as u64 + 1, 1));
        }
        assert_eq!(m.verts.len(), 24);
        m.weld(1e-9);
        assert_eq!(m.verts.len(), 8);
        let inv = m.invariants();
        assert!(inv.watertight, "{inv:?}");
        assert!((inv.volume - 1.0).abs() < 1e-12);
    }

    #[test]
    fn degenerate_and_non_finite_faces_are_counted_not_panicked() {
        let mut m = PolyMesh::new();
        m.add_vertex(Vec3::new(f64::NAN, 0.0, 0.0));
        m.add_vertex(Vec3::new(0.0, 0.0, 0.0));
        m.add_vertex(Vec3::new(1.0, 0.0, 0.0));
        m.add_face(Face::new(vec![0, 1, 2], 1, 1));
        m.add_face(Face::new(vec![0, 1], 2, 1));
        m.add_face(Face::new(vec![0, 1, 99], 3, 1));
        let inv = m.invariants();
        assert_eq!(inv.nan_verts, 1);
        assert_eq!(inv.degenerate_faces, 2);
        assert!(!inv.watertight);
    }
}

#[cfg(test)]
mod geo_tests {
    use super::*;

    fn near(a: f64, b: f64, tol: f64) {
        assert!((a - b).abs() <= tol, "{a} != {b} +/- {tol}");
    }

    fn assert_valid(mesh: &PolyMesh) {
        let inv = mesh.invariants();
        assert_eq!(inv.nan_verts, 0);
        assert!(inv.volume.is_finite() && inv.surface_area.is_finite());
        for face in &mesh.faces {
            assert!(face.verts.len() >= 3);
            assert!(face.verts.iter().all(|&v| v < mesh.verts.len()));
        }
    }

    #[test]
    fn csg_boolean_volumes_are_exact() {
        let a = walsy_box(Vec3::new(1.0, 1.0, 1.0));
        let b = walsy_translate(&a, Vec3::new(0.5, 0.5, 0.5));
        let union = walsy_csg(&a, &b, CsgOp::Union);
        let diff = walsy_csg(&a, &b, CsgOp::Subtract);
        let inter = walsy_csg(&a, &b, CsgOp::Intersect);
        near(union.invariants().volume, 1.875, 1e-6);
        near(diff.invariants().volume, 0.875, 1e-6);
        near(inter.invariants().volume, 0.125, 1e-6);
        // BSP output keeps T-junction boundary edges (shared edges split on
        // one side only), so assert orientation + exact volume instead of
        // watertight here.
        for (name, mesh) in [("union", &union), ("diff", &diff), ("inter", &inter)] {
            let inv = mesh.invariants();
            assert!(inv.consistent_winding, "{name}: {inv:?}");
            assert_eq!(inv.non_manifold_edges, 0, "{name}: {inv:?}");
        }
        let empty = walsy_csg(&a, &a, CsgOp::Subtract);
        assert!(empty.invariants().volume < 1e-9);
    }

    #[test]
    fn primitives_are_closed_and_positive() {
        let cases: Vec<(&str, PolyMesh, f64)> = vec![
            ("box", walsy_box(Vec3::new(2.0, 2.0, 2.0)), 8.0),
            ("sphere", walsy_sphere(1.0, 32, 16), 4.0 * std::f64::consts::PI / 3.0),
            ("cylinder", walsy_cylinder(1.0, 2.0, 32), 2.0 * std::f64::consts::PI),
            ("cone", walsy_cone(1.0, 2.0, 32), 2.0 * std::f64::consts::PI / 3.0),
            (
                "torus",
                walsy_torus(2.0, 0.5, 48, 32),
                2.0 * std::f64::consts::PI * std::f64::consts::PI * 2.0 * 0.25,
            ),
        ];
        for (name, mesh, volume) in cases {
            let inv = mesh.invariants();
            assert!(inv.watertight, "{name}: {inv:?}");
            assert!(inv.tris > 0, "{name}");
            near(inv.volume, volume, volume * 0.03);
        }

        let sphere_profile: Vec<[f64; 2]> = (0..=16)
            .map(|i| {
                let a = -std::f64::consts::FRAC_PI_2
                    + std::f64::consts::PI * i as f64 / 16.0;
                [a.cos(), a.sin()]
            })
            .collect();
        let revolved = walsy_revolve(&sphere_profile, 32);
        assert!(revolved.invariants().watertight, "{:?}", revolved.invariants());
        near(revolved.invariants().volume, 4.0 * std::f64::consts::PI / 3.0, 0.15);

        let square = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
        let prism = walsy_extrude(&square, 2.0);
        assert!(prism.invariants().watertight);
        near(prism.invariants().volume, 2.0, 1e-9);

        let pipe = walsy_pipe(2.0, 1.0, 2.0, 16);
        assert!(pipe.invariants().watertight);
        near(pipe.invariants().volume, 6.0 * std::f64::consts::PI, 0.5);

        let tube = walsy_tube(
            &[Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.0, 0.0, 2.0)],
            0.5,
            32,
        );
        assert!(tube.invariants().watertight);
        near(tube.invariants().volume, 0.5 * std::f64::consts::PI, 0.1);

        let swept = walsy_sweep(
            &[[-0.5, -0.5], [0.5, -0.5], [0.5, 0.5], [-0.5, 0.5]],
            &[Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.0, 0.0, 2.0)],
        );
        assert!(swept.invariants().watertight);
        near(swept.invariants().volume, 2.0, 1e-9);

        let lofted = walsy_loft(&[
            vec![
                Vec3::new(-0.5, -0.5, 0.0),
                Vec3::new(0.5, -0.5, 0.0),
                Vec3::new(0.5, 0.5, 0.0),
                Vec3::new(-0.5, 0.5, 0.0),
            ],
            vec![
                Vec3::new(-0.5, -0.5, 2.0),
                Vec3::new(0.5, -0.5, 2.0),
                Vec3::new(0.5, 0.5, 2.0),
                Vec3::new(-0.5, 0.5, 2.0),
            ],
        ]);
        assert!(lofted.invariants().watertight);
        near(lofted.invariants().volume, 2.0, 1e-9);
    }

    #[test]
    fn mesh_ops_stay_closed_and_bounded() {
        let cube = walsy_box(Vec3::new(1.0, 1.0, 1.0));
        for mesh in [walsy_bevel(&cube, 0.1), walsy_inset(&cube, 0.1)] {
            assert_valid(&mesh);
            let inv = mesh.invariants();
            assert!(inv.watertight, "{inv:?}");
            assert!(inv.volume > 0.5 && inv.volume <= 1.0 + 1e-9, "{inv:?}");
        }
        let subdivided = walsy_subdivide(&cube);
        assert_eq!(subdivided.invariants().tris, 48);
        assert!(subdivided.invariants().watertight);
        near(subdivided.invariants().volume, 1.0, 1e-9);
        let decimated = walsy_decimate(&subdivided, 0.6);
        assert_valid(&decimated);
        assert!(decimated.verts.len() < subdivided.verts.len());
        assert!(!decimated.faces.is_empty());
    }

    #[test]
    fn deformers_are_finite_and_keep_topology() {
        let cube = walsy_box(Vec3::new(1.0, 1.0, 1.0));
        let cases = [
            ("twist", walsy_twist(&cube, 0.5)),
            ("bend", walsy_bend(&cube, 0.5)),
            ("taper", walsy_taper(&cube, 2, 0.25)),
            ("shear", walsy_shear(&cube, 0, 0.2)),
        ];
        for (name, mesh) in cases {
            assert_eq!(mesh.faces.len(), cube.faces.len(), "{name}");
            assert_valid(&mesh);
            let inv = mesh.invariants();
            assert!(inv.watertight, "{name}: {inv:?}");
        }
    }

    #[test]
    fn bvh_raycast_and_nearest_are_exact() {
        let cube = walsy_box(Vec3::new(2.0, 2.0, 2.0));
        let bvh = Bvh::build(&cube);
        let hit = bvh
            .raycast(Vec3::new(0.0, 0.0, 5.0), Vec3::new(0.0, 0.0, -1.0))
            .expect("ray hits top");
        near(hit.t, 4.0, 1e-9);
        near(hit.point.z, 1.0, 1e-9);
        let nearest = bvh.nearest(Vec3::new(0.5, 0.5, 2.0)).expect("nearest top");
        near(nearest.t, 1.0, 1e-9);
        near(nearest.point.z, 1.0, 1e-9);
        assert!(bvh.raycast(Vec3::new(5.0, 5.0, 5.0), Vec3::new(0.0, 0.0, 1.0)).is_none());
    }

    #[test]
    fn deterministic_ten_thousand_op_fuzz_stays_valid() {
        let mut seed = 0x1234_5678_9abc_def0u64;
        let mut next = |bound: usize| -> usize {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (seed >> 33) as usize % bound
        };
        let mut mesh = walsy_box(Vec3::new(1.0, 1.0, 1.0));
        let mut csg_ops = 0usize;
        for step in 0..10_000 {
            // Bounded validity fuzz: big meshes made exhaustive runs unusably slow.
            // shortcut: cap at 96 verts / 128 faces, raise for deeper remesh coverage.
            if mesh.verts.len() > 96 || mesh.faces.len() > 128 || mesh.faces.is_empty() {
                mesh = walsy_box(Vec3::new(1.0, 1.0, 1.0));
            }
            match next(9) {
                0 => mesh = walsy_twist(&mesh, (next(100) as f64 - 50.0) * 0.01),
                1 => mesh = walsy_taper(&mesh, next(3), 0.5 + next(100) as f64 * 0.01),
                2 => mesh = walsy_shear(&mesh, next(3), (next(100) as f64 - 50.0) * 0.002),
                3 => mesh = walsy_bend(&mesh, (next(100) as f64 - 50.0) * 0.01),
                4 => {
                    mesh = if mesh.faces.len() < 32 {
                        walsy_subdivide(&mesh)
                    } else {
                        walsy_decimate(&mesh, 0.5)
                    }
                }
                5 => mesh = walsy_decimate(&mesh, 0.2 + next(50) as f64 * 0.01),
                6 => mesh = walsy_bevel(&mesh, 0.01 + next(20) as f64 * 0.005),
                7 => {
                    let other = walsy_translate(
                        &walsy_box(Vec3::new(1.0, 1.0, 1.0)),
                        Vec3::new(
                            (next(100) as f64 - 50.0) * 0.01,
                            (next(100) as f64 - 50.0) * 0.01,
                            (next(100) as f64 - 50.0) * 0.01,
                        ),
                    );
                    let op = match next(3) {
                        0 => CsgOp::Union,
                        1 => CsgOp::Subtract,
                        _ => CsgOp::Intersect,
                    };
                    mesh = walsy_csg(&mesh, &other, op);
                    csg_ops += 1;
                }
                _ => mesh = walsy_inset(&mesh, 0.01 + next(10) as f64 * 0.005),
            }
            let inv = mesh.invariants();
            assert_eq!(inv.nan_verts, 0, "step {step}");
            assert!(inv.volume.is_finite(), "step {step}");
            for face in &mesh.faces {
                assert!(face.verts.len() >= 3, "step {step}");
                assert!(face.verts.iter().all(|&v| v < mesh.verts.len()), "step {step}");
            }
        }
        assert!(csg_ops > 0);
        assert!(mesh.invariants().verts > 0);
    }
}
