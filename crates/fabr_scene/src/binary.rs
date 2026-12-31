//! Compact binary scene encoding (`FABRSCN\0` header). Mirrors the RON scene document
//! exactly; the string table deduplicates repeated names and asset paths.

use std::collections::HashMap;
use std::path::Path;

use fabr_math::{Quat, Vec3};

use crate::components::{
    AudioListener, AudioSource, BoxCollider, Camera, Light, LightKind, Material, MeshKind,
    MeshRenderer, MeshSource, Rigidbody, ScriptComponent, ShaderKind, SphereCollider,
    SpriteRenderer, Transform,
};
use crate::document::{Component, GameObject, ObjectId, Scene};

const MAGIC: &[u8; 8] = b"FABRSCN\0";
const VERSION: u32 = 1;

/// True when `bytes` start with the binary scene header.
pub fn is_binary(bytes: &[u8]) -> bool {
    bytes.starts_with(MAGIC)
}

/// True when `bytes` start with part of the binary header, e.g. a truncated or corrupted
/// binary scene that must not be parsed as RON text.
pub fn is_truncated_binary(bytes: &[u8]) -> bool {
    bytes.starts_with(b"FABR") && !is_binary(bytes)
}

struct Body {
    buf: Vec<u8>,
    strings: Vec<String>,
    index: HashMap<String, u32>,
}

impl Body {
    fn new() -> Self {
        Self {
            buf: Vec::new(),
            strings: Vec::new(),
            index: HashMap::new(),
        }
    }

    fn u8(&mut self, v: u8) {
        self.buf.push(v);
    }

    fn bool(&mut self, v: bool) {
        self.buf.push(u8::from(v));
    }

    fn f32(&mut self, v: f32) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    fn vec3(&mut self, v: Vec3) {
        self.f32(v.x);
        self.f32(v.y);
        self.f32(v.z);
    }

    fn quat(&mut self, q: Quat) {
        self.f32(q.x);
        self.f32(q.y);
        self.f32(q.z);
        self.f32(q.w);
    }

    fn varint(&mut self, mut v: u64) {
        loop {
            let byte = (v & 0x7f) as u8;
            v >>= 7;
            if v == 0 {
                self.buf.push(byte);
                break;
            }
            self.buf.push(byte | 0x80);
        }
    }

    fn string(&mut self, s: &str) {
        let id = match self.index.get(s) {
            Some(&id) => id,
            None => {
                let id = self.strings.len() as u32;
                self.strings.push(s.to_owned());
                self.index.insert(s.to_owned(), id);
                id
            }
        };
        self.varint(u64::from(id));
    }

    fn opt_string(&mut self, s: Option<&str>) {
        match s {
            Some(s) => {
                self.varint(1);
                self.string(s);
            }
            None => self.varint(0),
        }
    }

    fn material(&mut self, m: &Material) {
        self.u8(match m.shader {
            ShaderKind::Pbr => 0,
            ShaderKind::Unlit => 1,
            ShaderKind::Sprite => 2,
        });
        for c in m.base_color {
            self.f32(c);
        }
        self.f32(m.metallic);
        self.f32(m.roughness);
        self.opt_string(m.texture.as_deref());
    }

    fn component(&mut self, c: &Component) {
        match c {
            Component::Transform(t) => {
                self.u8(0);
                self.vec3(t.position);
                self.quat(t.rotation);
                self.vec3(t.scale);
            }
            Component::MeshRenderer(r) => {
                self.u8(1);
                match &r.mesh {
                    MeshSource::Primitive(kind) => {
                        self.u8(0);
                        self.u8(match kind {
                            MeshKind::Cube => 0,
                            MeshKind::Sphere => 1,
                            MeshKind::Plane => 2,
                        });
                    }
                    MeshSource::Asset(path) => {
                        self.u8(1);
                        self.string(path);
                    }
                }
                self.material(&r.material);
            }
            Component::Camera(cam) => {
                self.u8(2);
                self.f32(cam.field_of_view);
                self.f32(cam.near_clip);
                self.f32(cam.far_clip);
                self.bool(cam.orthographic);
                self.f32(cam.orthographic_size);
            }
            Component::Light(l) => {
                self.u8(3);
                self.u8(match l.kind {
                    LightKind::Directional => 0,
                    LightKind::Point => 1,
                });
                for c in l.color {
                    self.f32(c);
                }
                self.f32(l.intensity);
            }
            Component::Script(s) => {
                self.u8(4);
                self.string(&s.script);
            }
            Component::Rigidbody(r) => {
                self.u8(5);
                self.bool(r.use_gravity);
                self.bool(r.is_kinematic);
                self.f32(r.mass);
                self.vec3(r.velocity);
            }
            Component::BoxCollider(b) => {
                self.u8(6);
                self.vec3(b.size);
                self.bool(b.is_trigger);
            }
            Component::SphereCollider(s) => {
                self.u8(7);
                self.f32(s.radius);
                self.bool(s.is_trigger);
            }
            Component::AudioSource(a) => {
                self.u8(8);
                self.opt_string(a.clip.as_deref());
                self.f32(a.volume);
                self.bool(a.looping);
                self.bool(a.play_on_awake);
            }
            Component::AudioListener(_) => self.u8(9),
            Component::SpriteRenderer(s) => {
                self.u8(10);
                self.string(&s.texture);
                for c in s.color {
                    self.f32(c);
                }
                self.f32(s.size.x);
                self.f32(s.size.y);
            }
        }
    }
}

struct Reader<'a> {
    bytes: &'a [u8],
    pos: usize,
    strings: Vec<String>,
}

impl<'a> Reader<'a> {
    fn new(bytes: &'a [u8], strings: Vec<String>) -> Self {
        Self {
            bytes,
            pos: 0,
            strings,
        }
    }

    fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        let end = self
            .pos
            .checked_add(n)
            .ok_or_else(|| "binary scene: offset overflow".to_owned())?;
        if end > self.bytes.len() {
            return Err(format!(
                "binary scene: unexpected end at byte {} (need {n})",
                self.pos
            ));
        }
        let slice = &self.bytes[self.pos..end];
        self.pos = end;
        Ok(slice)
    }

    fn u8(&mut self) -> Result<u8, String> {
        Ok(self.take(1)?[0])
    }

    fn bool(&mut self) -> Result<bool, String> {
        match self.u8()? {
            0 => Ok(false),
            1 => Ok(true),
            other => Err(format!("binary scene: invalid bool {other}")),
        }
    }

    fn u32(&mut self) -> Result<u32, String> {
        let bytes = self.take(4)?;
        Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    fn f32(&mut self) -> Result<f32, String> {
        let bytes = self.take(4)?;
        Ok(f32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    fn varint(&mut self) -> Result<u64, String> {
        let mut out = 0u64;
        let mut shift = 0u32;
        loop {
            let byte = self.u8()?;
            if shift == 63 {
                if byte > 1 {
                    return Err("binary scene: varint overflow".to_owned());
                }
                out |= u64::from(byte) << 63;
                return Ok(out);
            }
            out |= u64::from(byte & 0x7f) << shift;
            if byte & 0x80 == 0 {
                return Ok(out);
            }
            shift += 7;
        }
    }

    fn string(&mut self) -> Result<String, String> {
        let id = self.varint()? as usize;
        self.strings
            .get(id)
            .cloned()
            .ok_or_else(|| format!("binary scene: string {id} out of range"))
    }

    fn opt_string(&mut self) -> Result<Option<String>, String> {
        match self.varint()? {
            0 => Ok(None),
            1 => Ok(Some(self.string()?)),
            other => Err(format!("binary scene: invalid option tag {other}")),
        }
    }

    fn vec3(&mut self) -> Result<Vec3, String> {
        Ok(Vec3::new(self.f32()?, self.f32()?, self.f32()?))
    }

    fn quat(&mut self) -> Result<Quat, String> {
        Ok(Quat::from_xyzw(
            self.f32()?,
            self.f32()?,
            self.f32()?,
            self.f32()?,
        ))
    }

    fn material(&mut self) -> Result<Material, String> {
        let shader = match self.u8()? {
            0 => ShaderKind::Pbr,
            1 => ShaderKind::Unlit,
            2 => ShaderKind::Sprite,
            other => return Err(format!("binary scene: invalid shader {other}")),
        };
        let base_color = [self.f32()?, self.f32()?, self.f32()?, self.f32()?];
        let metallic = self.f32()?;
        let roughness = self.f32()?;
        let texture = self.opt_string()?;
        Ok(Material {
            shader,
            base_color,
            metallic,
            roughness,
            texture,
        })
    }

    fn component(&mut self) -> Result<Component, String> {
        Ok(match self.u8()? {
            0 => Component::Transform(Transform {
                position: self.vec3()?,
                rotation: self.quat()?,
                scale: self.vec3()?,
            }),
            1 => {
                let mesh = match self.u8()? {
                    0 => MeshSource::Primitive(match self.u8()? {
                        0 => MeshKind::Cube,
                        1 => MeshKind::Sphere,
                        2 => MeshKind::Plane,
                        other => return Err(format!("binary scene: invalid primitive {other}")),
                    }),
                    1 => MeshSource::Asset(self.string()?),
                    other => return Err(format!("binary scene: invalid mesh tag {other}")),
                };
                let material = self.material()?;
                Component::MeshRenderer(MeshRenderer { mesh, material })
            }
            2 => Component::Camera(Camera {
                field_of_view: self.f32()?,
                near_clip: self.f32()?,
                far_clip: self.f32()?,
                orthographic: self.bool()?,
                orthographic_size: self.f32()?,
            }),
            3 => {
                let kind = match self.u8()? {
                    0 => LightKind::Directional,
                    1 => LightKind::Point,
                    other => return Err(format!("binary scene: invalid light kind {other}")),
                };
                let color = [self.f32()?, self.f32()?, self.f32()?];
                let intensity = self.f32()?;
                Component::Light(Light {
                    kind,
                    color,
                    intensity,
                })
            }
            4 => Component::Script(ScriptComponent {
                script: self.string()?,
            }),
            5 => Component::Rigidbody(Rigidbody {
                use_gravity: self.bool()?,
                is_kinematic: self.bool()?,
                mass: self.f32()?,
                velocity: self.vec3()?,
            }),
            6 => Component::BoxCollider(BoxCollider {
                size: self.vec3()?,
                is_trigger: self.bool()?,
            }),
            7 => Component::SphereCollider(SphereCollider {
                radius: self.f32()?,
                is_trigger: self.bool()?,
            }),
            8 => Component::AudioSource(AudioSource {
                clip: self.opt_string()?,
                volume: self.f32()?,
                looping: self.bool()?,
                play_on_awake: self.bool()?,
            }),
            9 => Component::AudioListener(AudioListener),
            10 => Component::SpriteRenderer(SpriteRenderer {
                texture: self.string()?,
                color: [self.f32()?, self.f32()?, self.f32()?, self.f32()?],
                size: fabr_math::Vec2::new(self.f32()?, self.f32()?),
            }),
            other => return Err(format!("binary scene: invalid component tag {other}")),
        })
    }

    fn object(&mut self) -> Result<GameObject, String> {
        let id = ObjectId(self.varint()?);
        let name = self.string()?;
        let flags = self.u8()?;
        if flags & !0b11 != 0 {
            return Err(format!("binary scene: invalid object flags {flags}"));
        }
        let parent = if flags & 2 != 0 {
            Some(ObjectId(self.varint()?))
        } else {
            None
        };
        let count = self.varint()? as usize;
        let mut components = Vec::with_capacity(count.min(16));
        for _ in 0..count {
            components.push(self.component()?);
        }
        Ok(GameObject {
            id,
            name,
            active: flags & 1 != 0,
            parent,
            components,
        })
    }
}

impl Scene {
    /// Encodes the scene in the compact binary format (deduplicated string table, varint ids,
    /// raw little-endian floats).
    pub fn to_binary(&self) -> Vec<u8> {
        let mut body = Body::new();
        body.string(&self.name);
        body.varint(self.next_id);
        body.varint(self.objects.len() as u64);
        for obj in &self.objects {
            body.varint(obj.id.0);
            body.string(&obj.name);
            let mut flags = u8::from(obj.active);
            if obj.parent.is_some() {
                flags |= 2;
            }
            body.u8(flags);
            if let Some(parent) = obj.parent {
                body.varint(parent.0);
            }
            body.varint(obj.components.len() as u64);
            for component in &obj.components {
                body.component(component);
            }
        }
        let mut out = Vec::with_capacity(32 + body.buf.len());
        out.extend_from_slice(MAGIC);
        out.extend_from_slice(&VERSION.to_le_bytes());
        out.extend_from_slice(&(body.strings.len() as u32).to_le_bytes());
        for s in &body.strings {
            out.extend_from_slice(&(s.len() as u32).to_le_bytes());
            out.extend_from_slice(s.as_bytes());
        }
        out.extend_from_slice(&body.buf);
        out
    }

    /// Decodes a scene produced by [`Scene::to_binary`].
    pub fn from_binary(bytes: &[u8]) -> Result<Self, String> {
        if !is_binary(bytes) {
            return Err("binary scene: missing FABRSCN header".to_owned());
        }
        let mut header = Reader::new(&bytes[MAGIC.len()..], Vec::new());
        let version = header.u32()?;
        if version != VERSION {
            return Err(format!(
                "binary scene: unsupported version {version} (expected {VERSION})"
            ));
        }
        let string_count = header.u32()? as usize;
        if string_count > bytes.len() {
            return Err(format!("binary scene: invalid string count {string_count}"));
        }
        let mut strings = Vec::with_capacity(string_count.min(1024));
        for _ in 0..string_count {
            let len = header.u32()? as usize;
            let raw = header.take(len)?;
            let text = std::str::from_utf8(raw)
                .map_err(|e| format!("binary scene: invalid UTF-8 string: {e}"))?;
            strings.push(text.to_owned());
        }
        let body_start = MAGIC.len() + header.pos;
        let mut reader = Reader::new(&bytes[body_start..], strings);
        let name = reader.string()?;
        let next_id = reader.varint()?;
        let count = reader.varint()? as usize;
        if count > reader.bytes.len() {
            return Err(format!("binary scene: invalid object count {count}"));
        }
        let mut objects = Vec::with_capacity(count.min(1024));
        for _ in 0..count {
            objects.push(reader.object()?);
        }
        if reader.pos != reader.bytes.len() {
            return Err(format!(
                "binary scene: {} trailing bytes",
                reader.bytes.len() - reader.pos
            ));
        }
        Ok(Scene {
            name,
            next_id,
            objects,
        })
    }

    /// Writes the binary encoding (used by the cook step and `Scene::load` auto-detection).
    pub fn save_binary(&self, path: &Path) -> Result<(), String> {
        let bytes = self.to_binary();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("create {}: {e}", parent.display()))?;
        }
        std::fs::write(path, bytes).map_err(|e| format!("write {}: {e}", path.display()))
    }
}
